use super::{QUERY_TIME, Step, Store, Value, column, count, internal, time_of};
use crate::data::common::{FILE_TIME, like_pattern, request_order};
use crate::data::requests::hour;
use crate::data::{
    Attachment, Category, Entry, MAX_ATTACHMENTS, NewAttachment, NewRequest, PER_PAGE, Page,
    Priority, RequestFilter, Status, WorkRequest, bounds,
};
use crate::outbox::Outbox;
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::{AssertSqlSafe, postgres::PgRow};
use zingy::{Email, WebError};

const SELECT: &str = "
    SELECT r.id, r.title, r.description, r.status, r.created_by, c.name AS requester,
           r.assigned_to, a.name AS assignee, r.version, r.priority, r.category_id,
           k.name AS category, r.due, r.created_at
    FROM requests r
    JOIN users c ON c.id = r.created_by
    LEFT JOIN users a ON a.id = r.assigned_to
    LEFT JOIN categories k ON k.id = r.category_id";

const FILTER: &str = "
    WHERE (r.title ILIKE $1 OR r.description ILIKE $1)
      AND ($2::text IS NULL OR r.status = $2)
      AND ($3::int IS NULL OR r.created_by = $3)
      AND ($4::int IS NULL OR r.assigned_to = $4)
      AND ($5::int IS NULL OR r.priority = $5)
      AND ($6::int IS NULL OR r.category_id = $6)
      AND ($7::date IS NULL OR (r.status IN ('open', 'in_progress') AND r.due < $7))
      AND (NOT $8 OR r.status IN ('open', 'in_progress'))
      AND (NOT $9 OR r.assigned_to IS NULL)
      AND ($10::date IS NULL OR r.due BETWEEN $10 AND $11)";

/// Values of [`FILTER`], in order.
fn filter_values<'a>(filter: &RequestFilter, pattern: &'a str) -> Vec<Value<'a>> {
    let (from, to) = filter.due_between.unzip();
    // Unassigned ones and the ones needed soon are only of interest while pending.
    let pending = filter.pending || filter.unassigned || from.is_some();
    vec![
        pattern.into(),
        Value::Text(filter.status.map(Status::name)),
        filter.created_by.into(),
        filter.assigned_to.into(),
        filter.priority.map(|priority| priority as i32).into(),
        filter.category_id.into(),
        filter.overdue_on.into(),
        pending.into(),
        filter.unassigned.into(),
        from.into(),
        to.into(),
    ]
}

impl Store {
    pub async fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        let pattern = like_pattern(&filter.text);
        let values = filter_values(filter, &pattern);
        let sql = format!("SELECT COUNT(*) AS n FROM requests r {FILTER}");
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
        let sql = r#"SELECT to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24') AS hour,
                            COUNT(*) AS n
                     FROM requests WHERE created_at >= $1::date::timestamp AT TIME ZONE 'UTC'
                     GROUP BY 1"#;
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
        let mut values = filter_values(filter, &pattern);
        values.extend([Value::Long(take as i64), Value::Long(skip as i64)]);
        let sql = format!(
            "{SELECT} {FILTER} ORDER BY {} LIMIT $12 OFFSET $13",
            request_order(filter.order)
        );
        let rows = self.rows(&sql, &values).await?;
        rows.iter().map(request).collect()
    }

    pub async fn get_request(&self, id: i32) -> Result<WorkRequest, WebError> {
        let sql = format!("{SELECT} WHERE r.id = $1");
        let rows = self.rows(&sql, &[id.into()]).await?;
        request(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create_request(&self, user_id: i32, new: &NewRequest) -> Result<i32, WebError> {
        let sql =
            "INSERT INTO requests (created_by, title, description, priority, category_id, due)
                   VALUES ($1, $2, $3, $4, $5, $6) RETURNING id";
        let values = [
            user_id.into(),
            new.title.as_str().into(),
            new.description.as_str().into(),
            (new.priority as i32).into(),
            new.category_id.into(),
            new.due.into(),
        ];
        let rows = self.rows(sql, &values).await?;
        let row = rows.first();
        column(
            row.ok_or_else(|| internal("the request got no number"))?,
            "id",
        )
    }

    pub async fn save_request(
        &self,
        r: &WorkRequest,
        user_id: i32,
        change: &str,
    ) -> Result<bool, WebError> {
        let sql = "WITH saved AS (
                       UPDATE requests SET status = $3, assigned_to = $4, priority = $7,
                              category_id = $8, due = $9, title = $10, description = $11,
                              version = version + 1
                       WHERE id = $1 AND version = $2 RETURNING id
                   )
                   INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT id, $5, FALSE, $6 FROM saved RETURNING id";
        let values = [
            r.id.into(),
            r.version.into(),
            r.status.name().into(),
            r.assigned_to.into(),
            user_id.into(),
            change.into(),
            (r.priority as i32).into(),
            r.category_id.into(),
            r.due.into(),
            r.title.as_str().into(),
            r.description.as_str().into(),
        ];
        Ok(!self.rows(sql, &values).await?.is_empty())
    }

    pub async fn delete_request(&self, id: i32, only_open: bool) -> Result<bool, WebError> {
        // The lock keeps anyone from handling it or commenting on it meanwhile, so all the
        // steps find it the same.
        const WHICH: &str = "SELECT id FROM requests WHERE id = $1 AND (NOT $2 OR status = 'open')";
        let values = [id.into(), only_open.into()];
        let lock = format!("{WHICH} FOR UPDATE");
        let files = format!("DELETE FROM attachments WHERE request_id IN ({WHICH})");
        let entries = format!("DELETE FROM request_entries WHERE request_id IN ({WHICH})");
        let request = format!("DELETE FROM requests WHERE id IN ({WHICH}) RETURNING id");
        let steps: [Step; 4] = [
            (&lock, &values),
            (&files, &values),
            (&entries, &values),
            (&request, &values),
        ];
        Ok(!self.steps(QUERY_TIME, &steps).await?.is_empty())
    }

    pub async fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        // The lock waits for whoever is deleting it.
        let sql = "INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT id, $2, TRUE, $3 FROM requests WHERE id = $1 FOR KEY SHARE
                   RETURNING id";
        self.change(sql, &[id.into(), user_id.into(), text.into()])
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
        let sql = "INSERT INTO categories (name) VALUES ($1)
                   ON CONFLICT (fold(name)) DO NOTHING RETURNING id";
        Ok(!self.rows(sql, &[name.into()]).await?.is_empty())
    }

    pub async fn update_category(&self, c: &Category) -> Result<bool, WebError> {
        // The lock keeps two people from giving two categories the same name.
        let lock = "LOCK TABLE categories IN SHARE ROW EXCLUSIVE MODE";
        let sql = "UPDATE categories SET name = $2, active = $3
                   WHERE id = $1 AND NOT EXISTS (
                       SELECT 1 FROM categories WHERE fold(name) = fold($2) AND id <> $1)
                   RETURNING id";
        let values = [c.id.into(), c.name.as_str().into(), c.active.into()];
        let steps: [Step; 2] = [(lock, &[]), (sql, &values)];
        Ok(!self.steps(QUERY_TIME, &steps).await?.is_empty())
    }

    pub async fn add_attachment(&self, file: NewAttachment) -> Result<bool, WebError> {
        // The lock keeps two simultaneous files from both being the last one.
        let lock = "SELECT id FROM requests WHERE id = $1 FOR UPDATE";
        let sql = "WITH added AS (
                       INSERT INTO attachments (request_id, user_id, name, size, content)
                       SELECT id, $2, $3, $4, $5 FROM requests
                       WHERE id = $1
                         AND (SELECT COUNT(*) FROM attachments WHERE request_id = $1) < $6
                       RETURNING request_id, user_id, name
                   )
                   INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT request_id, user_id, FALSE, 'File added: ' || name FROM added
                   RETURNING id";
        let values = [
            file.request_id.into(),
            file.user_id.into(),
            file.name.as_str().into(),
            (file.content.len() as i32).into(),
            file.content.as_slice().into(),
            Value::Long(MAX_ATTACHMENTS as i64),
        ];
        let steps: [Step; 2] = [(lock, &values[..1]), (sql, &values)];
        Ok(!self.steps(FILE_TIME, &steps).await?.is_empty())
    }

    pub async fn list_attachments(&self, request: i32) -> Result<Vec<Attachment>, WebError> {
        let sql = "SELECT f.id, f.name, f.size, f.user_id, u.name AS author, f.created_at
                   FROM attachments f JOIN users u ON u.id = f.user_id
                   WHERE f.request_id = $1 ORDER BY f.id";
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
        let sql = "SELECT name, content FROM attachments WHERE id = $1 AND request_id = $2";
        let steps: [Step; 1] = [(sql, &[id.into(), request.into()])];
        let rows = self.steps(FILE_TIME, &steps).await?;
        let row = rows.first().ok_or(WebError::NotFound)?;
        Ok((column(row, "name")?, column(row, "content")?))
    }

    pub async fn delete_attachment(
        &self,
        request: i32,
        id: i32,
        user_id: i32,
    ) -> Result<(), WebError> {
        let sql = "WITH gone AS (
                       DELETE FROM attachments WHERE id = $1 AND request_id = $2
                       RETURNING request_id, name
                   )
                   INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT request_id, $3, FALSE, 'File deleted: ' || name FROM gone
                   RETURNING id";
        self.change(sql, &[id.into(), request.into(), user_id.into()])
            .await
    }

    pub async fn remind(
        &self,
        by: NaiveDate,
        outbox: &Outbox,
        emails: impl FnOnce(&[WorkRequest]) -> Vec<Email> + Send,
    ) -> Result<(), WebError> {
        // From there on, `requests` are only the ones it has just marked.
        let sql = format!(
            "WITH requests AS (
                 UPDATE requests SET reminded_for = due
                 WHERE status IN ('open', 'in_progress') AND due <= $1
                   AND reminded_for IS DISTINCT FROM due
                 RETURNING *
             )
             {SELECT} ORDER BY r.due, r.id"
        );
        // Without the commit, everything is undone.
        let mut transaction = self.0.begin().await.map_err(internal)?;
        let rows = sqlx::query(AssertSqlSafe(sql)).bind(by);
        let rows = rows.fetch_all(&mut *transaction).await.map_err(internal)?;
        let due: Vec<_> = rows.iter().map(request).collect::<Result<_, _>>()?;
        for email in emails(&due) {
            outbox.add_within(&mut *transaction, email).await?;
        }
        transaction.commit().await.map_err(internal)
    }

    pub async fn request_entries(&self, id: i32) -> Result<Vec<Entry>, WebError> {
        let sql = "SELECT e.user_id, u.name AS author, e.comment, e.text, e.created_at
                   FROM request_entries e JOIN users u ON u.id = e.user_id
                   WHERE e.request_id = $1 ORDER BY e.id";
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

fn request(row: &PgRow) -> Result<WorkRequest, WebError> {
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
