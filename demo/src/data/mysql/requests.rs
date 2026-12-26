use super::{Client, failed};
use super::{QUERY_TIME, Store, Value, column, count, internal, new_id, places, time_of};
use crate::data::common::{FILE_TIME, like_pattern, request_order};
use crate::data::requests::hour;
use crate::data::{
    Attachment, Category, Entry, MAX_ATTACHMENTS, NewAttachment, NewRequest, PER_PAGE, Page,
    Priority, RequestFilter, Status, WorkRequest, bounds,
};
use crate::outbox::Outbox;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::{Row, mysql::MySqlRow};
use zingy::{Email, WebError};

const SELECT: &str = "
    SELECT r.id, r.title, r.description, r.status, r.created_by, c.name AS requester,
           r.assigned_to, a.name AS assignee, r.version, r.priority, r.category_id,
           k.name AS category, r.due, r.created_at
    FROM requests r
    JOIN users c ON c.id = r.created_by
    LEFT JOIN users a ON a.id = r.assigned_to
    LEFT JOIN categories k ON k.id = r.category_id";

const PENDING: &str = "r.status IN ('open', 'in_progress')";

const ENTRY: &str =
    "INSERT INTO request_entries (request_id, user_id, comment, text) VALUES (?, ?, FALSE, ?)";

/// What goes after `WHERE`, and its values. They have no number, so each one goes once and in
/// order: only the conditions that filter something are there.
fn conditions<'a>(filter: &RequestFilter, pattern: &'a str) -> (String, Vec<Value<'a>>) {
    let mut sql = String::from("(r.title LIKE ? OR r.description LIKE ?)");
    let mut values = vec![pattern.into(), pattern.into()];
    if let Some(status) = filter.status {
        sql += " AND r.status = ?";
        values.push(status.name().into());
    }
    let numbers = [
        ("r.created_by", filter.created_by),
        ("r.assigned_to", filter.assigned_to),
        ("r.priority", filter.priority.map(|p| p as i32)),
        ("r.category_id", filter.category_id),
    ];
    for (name, number) in numbers {
        if number.is_some() {
            sql += &format!(" AND {name} = ?");
            values.push(number.into());
        }
    }
    if filter.overdue_on.is_some() {
        sql += &format!(" AND {PENDING} AND r.due < ?");
        values.push(filter.overdue_on.into());
    }
    if filter.pending {
        sql += &format!(" AND {PENDING}");
    }
    // Unassigned ones and the ones needed soon are only of interest while pending.
    if filter.unassigned {
        sql += &format!(" AND {PENDING} AND r.assigned_to IS NULL");
    }
    if let Some((from, to)) = filter.due_between {
        sql += &format!(" AND {PENDING} AND r.due BETWEEN ? AND ?");
        values.extend([Value::Day(Some(from)), Value::Day(Some(to))]);
    }
    (sql, values)
}

impl Store {
    pub async fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        let pattern = like_pattern(&filter.text);
        let (conditions, values) = conditions(filter, &pattern);
        let sql = format!("SELECT COUNT(*) AS n FROM requests r WHERE {conditions}");
        let count = count(&self.rows(&sql, &values).await?)?;
        let (current, total) = bounds(count, page);
        let rows = self.some_requests(filter, (current - 1) * PER_PAGE, PER_PAGE);
        Ok(Page {
            rows: rows.await?,
            current,
            total,
        })
    }

    pub async fn requests_by_hour(
        &self,
        from: NaiveDate,
    ) -> Result<Vec<(NaiveDateTime, u64)>, WebError> {
        let sql = "SELECT DATE_FORMAT(created_at, '%Y-%m-%dT%H') AS hour, COUNT(*) AS n
                   FROM requests WHERE created_at >= ? GROUP BY hour";
        let rows = self.rows(sql, &[Some(from).into()]).await?;
        rows.iter()
            .map(|row| {
                let (text, n): (String, i64) = (column(row, "hour")?, column(row, "n")?);
                let hour = hour(&text).ok_or_else(|| internal(format!("unknown hour {text}")))?;
                Ok((hour, n as u64))
            })
            .collect()
    }

    pub async fn all_requests(
        &self,
        filter: &RequestFilter,
        max: usize,
    ) -> Result<Vec<WorkRequest>, WebError> {
        self.some_requests(filter, 0, max).await
    }

    async fn some_requests(
        &self,
        filter: &RequestFilter,
        skip: usize,
        take: usize,
    ) -> Result<Vec<WorkRequest>, WebError> {
        let pattern = like_pattern(&filter.text);
        let (conditions, mut values) = conditions(filter, &pattern);
        values.extend([Value::Long(take as i64), Value::Long(skip as i64)]);
        let sql = format!(
            "{SELECT} WHERE {conditions} ORDER BY {} LIMIT ? OFFSET ?",
            request_order(filter.order)
        );
        let rows = self.rows(&sql, &values).await?;
        rows.iter().map(request).collect()
    }

    pub async fn get_request(&self, id: i32) -> Result<WorkRequest, WebError> {
        let sql = format!("{SELECT} WHERE r.id = ?");
        let rows = self.rows(&sql, &[id.into()]).await?;
        request(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create_request(&self, user_id: i32, new: &NewRequest) -> Result<i32, WebError> {
        let sql =
            "INSERT INTO requests (created_by, title, description, priority, category_id, due)
                   VALUES (?, ?, ?, ?, ?, ?)";
        let values = [
            user_id.into(),
            new.title.as_str().into(),
            new.description.as_str().into(),
            (new.priority as i32).into(),
            new.category_id.into(),
            new.due.into(),
        ];
        new_id(&self.run(sql, &values).await?)
    }

    pub async fn save_request(
        &self,
        r: &WorkRequest,
        user_id: i32,
        change: &str,
    ) -> Result<bool, WebError> {
        let sql = "UPDATE requests SET status = ?, assigned_to = ?, priority = ?, category_id = ?,
                          due = ?, title = ?, description = ?, version = version + 1
                   WHERE id = ? AND version = ?";
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            let values = [
                r.status.name().into(),
                r.assigned_to.into(),
                (r.priority as i32).into(),
                r.category_id.into(),
                r.due.into(),
                r.title.as_str().into(),
                r.description.as_str().into(),
                r.id.into(),
                r.version.into(),
            ];
            let saved = client.execute(sql, &values).await? > 0;
            if saved {
                let values = [r.id.into(), user_id.into(), change.into()];
                client.execute(ENTRY, &values).await?;
            }
            client.commit().await?;
            Ok(saved)
        })
        .await
    }

    pub async fn delete_request(&self, id: i32, only_open: bool) -> Result<bool, WebError> {
        // The lock keeps anyone from handling it or commenting on it meanwhile.
        let lock = "SELECT id FROM requests WHERE id = ? AND (NOT ? OR status = 'open') FOR UPDATE";
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            let rows = client.rows(lock, &[id.into(), only_open.into()]).await?;
            let found = !rows.is_empty();
            if found {
                for sql in [
                    "DELETE FROM attachments WHERE request_id = ?",
                    "DELETE FROM request_entries WHERE request_id = ?",
                    "DELETE FROM requests WHERE id = ?",
                ] {
                    client.execute(sql, &[id.into()]).await?;
                }
            }
            client.commit().await?;
            Ok(found)
        })
        .await
    }

    pub async fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        // The lock waits for whoever is deleting it.
        let sql = "INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT id, ?, TRUE, ? FROM requests WHERE id = ? FOR SHARE";
        self.change(sql, &[user_id.into(), text.into(), id.into()])
            .await
    }

    pub async fn list_categories(&self) -> Result<Vec<Category>, WebError> {
        let sql = "SELECT id, name, active FROM categories ORDER BY name";
        let category = |row| {
            Ok(Category {
                id: column(row, "id")?,
                name: column(row, "name")?,
                active: column(row, "active")?,
            })
        };
        self.rows(sql, &[]).await?.iter().map(category).collect()
    }

    pub async fn create_category(&self, name: &str) -> Result<bool, WebError> {
        let sql = "INSERT INTO categories (name) VALUES (?)";
        Ok(self.change_unique(sql, &[name.into()]).await?.is_some())
    }

    pub async fn update_category(&self, c: &Category) -> Result<bool, WebError> {
        let sql = "UPDATE categories SET name = ?, active = ? WHERE id = ?";
        let values = [c.name.as_str().into(), c.active.into(), c.id.into()];
        let saved = self.change_unique(sql, &values).await?;
        Ok(saved.is_some_and(|saved| saved.rows_affected() > 0))
    }

    pub async fn add_attachment(&self, file: NewAttachment) -> Result<bool, WebError> {
        // The lock keeps two simultaneous files from both being the last one.
        let lock = "SELECT id FROM requests WHERE id = ? FOR UPDATE";
        let sql = "INSERT INTO attachments (request_id, user_id, name, size, content)
                   SELECT r.id, ?, ?, ?, ? FROM requests r
                   WHERE r.id = ?
                     AND (SELECT COUNT(*) FROM attachments WHERE request_id = r.id) < ?";
        let (id, user) = (file.request_id.into(), file.user_id.into());
        let file = &file;
        self.within(FILE_TIME, |mut client| async move {
            client.begin().await?;
            client.rows(lock, &[id]).await?;
            let values = [
                user,
                file.name.as_str().into(),
                (file.content.len() as i32).into(),
                file.content.as_slice().into(),
                id,
                Value::Long(MAX_ATTACHMENTS as i64),
            ];
            let added = client.execute(sql, &values).await? > 0;
            if added {
                let text = format!("File added: {}", file.name);
                client
                    .execute(ENTRY, &[id, user, text.as_str().into()])
                    .await?;
            }
            client.commit().await?;
            Ok(added)
        })
        .await
    }

    pub async fn list_attachments(&self, request: i32) -> Result<Vec<Attachment>, WebError> {
        let sql = "SELECT f.id, f.name, f.size, f.user_id, u.name AS author, f.created_at
                   FROM attachments f JOIN users u ON u.id = f.user_id
                   WHERE f.request_id = ? ORDER BY f.id";
        let file = |row| {
            Ok(Attachment {
                id: column(row, "id")?,
                name: column(row, "name")?,
                size: column(row, "size")?,
                user_id: column(row, "user_id")?,
                author: column(row, "author")?,
                created_at: time_of(row, "created_at")?,
            })
        };
        let rows = self.rows(sql, &[request.into()]).await?;
        rows.iter().map(file).collect()
    }

    pub async fn get_attachment(
        &self,
        request: i32,
        id: i32,
    ) -> Result<(String, Vec<u8>), WebError> {
        let sql = "SELECT name, content FROM attachments WHERE id = ? AND request_id = ?";
        let values = [id.into(), request.into()];
        let rows = self.rows_within(FILE_TIME, sql, &values).await?;
        let row = rows.first().ok_or(WebError::NotFound)?;
        Ok((column(row, "name")?, column(row, "content")?))
    }

    pub async fn delete_attachment(
        &self,
        request: i32,
        id: i32,
        user_id: i32,
    ) -> Result<(), WebError> {
        // The lock tells who deletes it, if there are two at once.
        let lock = "SELECT name FROM attachments WHERE id = ? AND request_id = ? FOR UPDATE";
        let deleted = self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            let rows = client.rows(lock, &[id.into(), request.into()]).await?;
            if let Some(row) = rows.first() {
                let sql = "DELETE FROM attachments WHERE id = ?";
                client.execute(sql, &[id.into()]).await?;
                let text = format!("File deleted: {}", row.try_get::<String, _>("name")?);
                let values = [request.into(), user_id.into(), text.as_str().into()];
                client.execute(ENTRY, &values).await?;
            }
            client.commit().await?;
            Ok(!rows.is_empty())
        });
        deleted.await?.then_some(()).ok_or(WebError::NotFound)
    }

    pub async fn remind(
        &self,
        by: NaiveDate,
        outbox: &Outbox,
        emails: impl FnOnce(&[WorkRequest]) -> Vec<Email> + Send,
    ) -> Result<(), WebError> {
        // Whoever else is doing this waits here, and then finds them marked.
        let due = format!(
            "{SELECT} WHERE {PENDING} AND r.due <= ? AND NOT r.reminded_for <=> r.due
             ORDER BY r.due, r.id FOR UPDATE OF r"
        );
        let mark_and_add = async {
            let mut client = Client::new(self.0.acquire().await.map_err(internal)?);
            client.begin().await.map_err(failed)?;
            let rows = client.rows(&due, &[Some(by).into()]).await;
            let rows = rows.map_err(failed)?;
            let due: Vec<_> = rows.iter().map(request).collect::<Result<_, _>>()?;
            if !due.is_empty() {
                // By number: there can already be others that no email is about.
                let mark = format!(
                    "UPDATE requests SET reminded_for = due WHERE id IN ({})",
                    places("?", due.len())
                );
                let ids: Vec<Value> = due.iter().map(|r| r.id.into()).collect();
                client.execute(&mark, &ids).await.map_err(failed)?;
            }
            for email in emails(&due) {
                outbox.add_within(&mut *client.pooled, email).await?;
            }
            client.commit().await.map_err(failed)
        };
        // Boxed for the same reason as `Query`.
        let done = tokio::time::timeout(FILE_TIME, Box::pin(mark_and_add)).await;
        done.map_err(|_| WebError::Busy("the reminders took too long".into()))?
    }

    pub async fn request_entries(&self, id: i32) -> Result<Vec<Entry>, WebError> {
        let sql = "SELECT e.user_id, u.name AS author, e.comment, e.text, e.created_at
                   FROM request_entries e JOIN users u ON u.id = e.user_id
                   WHERE e.request_id = ? ORDER BY e.id";
        let entry = |row| {
            Ok(Entry {
                user_id: column(row, "user_id")?,
                author: column(row, "author")?,
                comment: column(row, "comment")?,
                text: column(row, "text")?,
                created_at: time_of(row, "created_at")?,
            })
        };
        let rows = self.rows(sql, &[id.into()]).await?;
        rows.iter().map(entry).collect()
    }
}

fn request(row: &MySqlRow) -> Result<WorkRequest, WebError> {
    let status: String = column(row, "status")?;
    let priority: i32 = column(row, "priority")?;
    Ok(WorkRequest {
        id: column(row, "id")?,
        title: column(row, "title")?,
        description: column(row, "description")?,
        status: Status::from_name(&status)
            .ok_or_else(|| internal(format!("unknown status {status}")))?,
        priority: Priority::from_number(priority)
            .ok_or_else(|| internal(format!("unknown priority {priority}")))?,
        category_id: column(row, "category_id")?,
        category: column(row, "category")?,
        due: column(row, "due")?,
        created_by: column(row, "created_by")?,
        requester: column(row, "requester")?,
        assigned_to: column(row, "assigned_to")?,
        assignee: column(row, "assignee")?,
        created_at: time_of(row, "created_at")?,
        version: column(row, "version")?,
    })
}
