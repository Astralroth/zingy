use super::{Store, column, internal};
use crate::data::common::{FILE_TIME, like_pattern, request_order};
use crate::data::requests::hour;
use crate::data::{
    Attachment, Category, Entry, MAX_ATTACHMENTS, NewAttachment, NewRequest, PER_PAGE, Page,
    Priority, RequestFilter, Status, WorkRequest, bounds,
};
use crate::outbox::Outbox;
use chrono::{NaiveDate, NaiveDateTime};
use mssql_rs::{PooledConnection, Row, ToSql};
use zingy::{Email, WebError};

const SELECT: &str = "
    SELECT r.id, r.title, r.description, r.status, r.created_by, c.name AS requester,
           r.assigned_to, a.name AS assignee, r.version,
           r.priority, r.category_id, k.name AS category, CONVERT(NVARCHAR(10), r.due, 23) AS due,
           CONVERT(NVARCHAR(19), r.created_at, 126) + 'Z' AS created_at
    FROM requests r
    JOIN users c ON c.id = r.created_by
    LEFT JOIN users a ON a.id = r.assigned_to
    LEFT JOIN categories k ON k.id = r.category_id";

const FILTER: &str = r"
    WHERE (r.title LIKE @P1 ESCAPE '\' OR r.description LIKE @P1 ESCAPE '\')
      AND (@P2 = '' OR r.status = @P2)
      AND (@P3 = 0 OR r.created_by = @P3)
      AND (@P4 = 0 OR r.assigned_to = @P4)
      AND (@P5 = 0 OR r.priority = @P5)
      AND (@P6 = 0 OR r.category_id = @P6)
      AND (@P7 = '' OR (r.status IN ('open', 'in_progress')
                        AND r.due < CONVERT(DATE, NULLIF(@P7, ''), 23)))
      AND (@P8 = 0 OR r.status IN ('open', 'in_progress'))
      AND (@P9 = 0 OR r.assigned_to IS NULL)
      AND (@P10 = '' OR r.due BETWEEN CONVERT(DATE, NULLIF(@P10, ''), 23)
                                  AND CONVERT(DATE, NULLIF(@P11, ''), 23))";

/// Empty if there is no date.
fn day(date: Option<NaiveDate>) -> String {
    date.map(|date| date.to_string()).unwrap_or_default()
}

/// Parameters of [`FILTER`], in order.
fn filter_params(filter: &RequestFilter) -> Vec<Box<dyn ToSql>> {
    let number = |filter: Option<i32>| Box::new(filter.unwrap_or(0));
    let (from, to) = filter.due_between.unzip();
    // Unassigned ones and the ones needed soon are only of interest while pending.
    let pending = filter.pending || filter.unassigned || from.is_some();
    vec![
        Box::new(like_pattern(&filter.text)),
        Box::new(filter.status.map_or("", Status::name)),
        number(filter.created_by),
        number(filter.assigned_to),
        number(filter.priority.map(|priority| priority as i32)),
        number(filter.category_id),
        Box::new(day(filter.overdue_on)),
        Box::new(pending),
        Box::new(filter.unassigned),
        Box::new(day(from)),
        Box::new(day(to)),
    ]
}

impl Store {
    pub async fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        let params = filter_params(filter);
        let params: Vec<&dyn ToSql> = params.iter().map(|p| &**p).collect();
        let sql = format!("SELECT COUNT_BIG(*) AS n FROM requests r {FILTER}");
        let count = self.rows(&sql, &params).await?;
        let count: i64 = column(count.first().ok_or(WebError::NotFound)?, "n")?;
        let (current, total) = bounds(count as usize, page);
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
        let sql = "SELECT CONVERT(NVARCHAR(13), created_at, 126) AS hour, COUNT(*) AS n
                   FROM requests WHERE created_at >= CONVERT(DATE, @P1, 23)
                   GROUP BY CONVERT(NVARCHAR(13), created_at, 126)";
        let rows = self.rows(sql, &[&day(Some(from))]).await?;
        rows.iter()
            .map(|row| {
                let (text, n): (String, i32) = (column(row, "hour")?, column(row, "n")?);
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
        let mut params = filter_params(filter);
        params.push(Box::new(skip as i64));
        params.push(Box::new(take as i64));
        let params: Vec<&dyn ToSql> = params.iter().map(|p| &**p).collect();
        let sql = format!(
            "{SELECT} {FILTER} ORDER BY {}
             OFFSET @P12 ROWS FETCH NEXT @P13 ROWS ONLY",
            request_order(filter.order)
        );
        self.rows(&sql, &params)
            .await?
            .iter()
            .map(request)
            .collect()
    }

    pub async fn get_request(&self, id: i32) -> Result<WorkRequest, WebError> {
        let rows = self
            .rows(&format!("{SELECT} WHERE r.id = @P1"), &[&id])
            .await?;
        request(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create_request(&self, user_id: i32, new: &NewRequest) -> Result<i32, WebError> {
        let sql =
            "INSERT INTO requests (created_by, title, description, priority, category_id, due)
                   OUTPUT INSERTED.id
                   VALUES (@P1, @P2, @P3, @P4, NULLIF(@P5, 0), CONVERT(DATE, NULLIF(@P6, ''), 23))";
        let (priority, category) = (new.priority as i32, new.category_id.unwrap_or(0));
        let due = day(new.due);
        let params: [&dyn ToSql; 6] = [
            &user_id,
            &new.title,
            &new.description,
            &priority,
            &category,
            &due,
        ];
        let rows = self.rows(sql, &params).await?;
        column(
            rows.first()
                .ok_or_else(|| internal("the request got no number"))?,
            "id",
        )
    }

    pub async fn save_request(
        &self,
        r: &WorkRequest,
        user_id: i32,
        change: &str,
    ) -> Result<bool, WebError> {
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   UPDATE requests SET status = @P3, assigned_to = NULLIF(@P4, 0), priority = @P7,
                          category_id = NULLIF(@P8, 0), due = CONVERT(DATE, NULLIF(@P9, ''), 23),
                          title = @P10, description = @P11, version += 1
                   WHERE id = @P1 AND version = @P2;
                   IF @@ROWCOUNT = 1
                       INSERT INTO request_entries (request_id, user_id, comment, text)
                       VALUES (@P1, @P5, 0, @P6);
                   COMMIT;";
        let (assigned_to, category) = (r.assigned_to.unwrap_or(0), r.category_id.unwrap_or(0));
        let (status, priority, due) = (r.status.name(), r.priority as i32, day(r.due));
        let params: [&dyn ToSql; 11] = [
            &r.id,
            &r.version,
            &status,
            &assigned_to,
            &user_id,
            &change,
            &priority,
            &category,
            &due,
            &r.title,
            &r.description,
        ];
        let changed = self.execute(sql, &params).await?;
        Ok(changed > 0)
    }

    pub async fn delete_request(&self, id: i32, only_open: bool) -> Result<bool, WebError> {
        // The lock keeps anyone from handling it or commenting on it meanwhile.
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   DECLARE @id INT;
                   SELECT @id = id FROM requests WITH (XLOCK, HOLDLOCK)
                   WHERE id = @P1 AND (@P2 = 0 OR status = 'open');
                   DELETE FROM attachments WHERE request_id = @id;
                   DELETE FROM request_entries WHERE request_id = @id;
                   DELETE FROM requests WHERE id = @id;
                   COMMIT;";
        Ok(self.execute(sql, &[&id, &only_open]).await? > 0)
    }

    pub async fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT id, @P2, 1, @P3 FROM requests WITH (UPDLOCK, HOLDLOCK) WHERE id = @P1";
        self.change(sql, &[&id, &user_id, &text]).await
    }

    pub async fn list_categories(&self) -> Result<Vec<Category>, WebError> {
        let rows = self
            .rows("SELECT id, name, active FROM categories ORDER BY name", &[])
            .await?;
        let category = |row| {
            Ok(Category {
                id: column(row, "id")?,
                name: column(row, "name")?,
                active: column(row, "active")?,
            })
        };
        rows.iter().map(category).collect()
    }

    pub async fn create_category(&self, name: &str) -> Result<bool, WebError> {
        let sql = "INSERT INTO categories (name) SELECT @P1
                   WHERE NOT EXISTS (SELECT 1 FROM categories WITH (UPDLOCK, HOLDLOCK) WHERE name = @P1)";
        Ok(self.execute(sql, &[&name]).await? == 1)
    }

    pub async fn update_category(&self, c: &Category) -> Result<bool, WebError> {
        let sql = "UPDATE categories SET name = @P2, active = @P3
                   WHERE id = @P1 AND NOT EXISTS (
                       SELECT 1 FROM categories WITH (UPDLOCK, HOLDLOCK) WHERE name = @P2 AND id <> @P1)";
        Ok(self.execute(sql, &[&c.id, &c.name, &c.active]).await? == 1)
    }

    pub async fn add_attachment(&self, file: NewAttachment) -> Result<bool, WebError> {
        // The lock keeps two simultaneous files from both being the last one.
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   INSERT INTO attachments (request_id, user_id, name, size, content)
                   SELECT id, @P2, @P3, @P4, @P5 FROM requests WITH (UPDLOCK, HOLDLOCK)
                   WHERE id = @P1
                     AND (SELECT COUNT(*) FROM attachments WHERE request_id = @P1) < @P6;
                   IF @@ROWCOUNT = 1
                       INSERT INTO request_entries (request_id, user_id, comment, text)
                       VALUES (@P1, @P2, 0, N'File added: ' + @P3);
                   COMMIT;";
        let (size, max) = (file.content.len() as i32, MAX_ATTACHMENTS as i32);
        let params: [&dyn ToSql; 6] = [
            &file.request_id,
            &file.user_id,
            &file.name,
            &size,
            &file.content,
            &max,
        ];
        Ok(self.execute_within(FILE_TIME, sql, &params).await? > 0)
    }

    pub async fn list_attachments(&self, request: i32) -> Result<Vec<Attachment>, WebError> {
        let sql = "SELECT f.id, f.name, f.size, f.user_id, u.name AS author,
                          CONVERT(NVARCHAR(19), f.created_at, 126) + 'Z' AS created_at
                   FROM attachments f JOIN users u ON u.id = f.user_id
                   WHERE f.request_id = @P1 ORDER BY f.id";
        let file = |row| {
            Ok(Attachment {
                id: column(row, "id")?,
                name: column(row, "name")?,
                size: column(row, "size")?,
                user_id: column(row, "user_id")?,
                author: column(row, "author")?,
                created_at: column(row, "created_at")?,
            })
        };
        self.rows(sql, &[&request])
            .await?
            .iter()
            .map(file)
            .collect()
    }

    pub async fn get_attachment(
        &self,
        request: i32,
        id: i32,
    ) -> Result<(String, Vec<u8>), WebError> {
        let sql = "SELECT name, content FROM attachments WHERE id = @P1 AND request_id = @P2";
        let params: [&dyn ToSql; 2] = [&id, &request];
        let rows = self.rows_within(FILE_TIME, sql, &params).await?;
        let row = rows.first().ok_or(WebError::NotFound)?;
        Ok((column(row, "name")?, column(row, "content")?))
    }

    pub async fn delete_attachment(
        &self,
        request: i32,
        id: i32,
        user_id: i32,
    ) -> Result<(), WebError> {
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   INSERT INTO request_entries (request_id, user_id, comment, text)
                   SELECT request_id, @P3, 0, N'File deleted: ' + name
                   FROM attachments WITH (UPDLOCK, HOLDLOCK) WHERE id = @P1 AND request_id = @P2;
                   DELETE FROM attachments WHERE id = @P1 AND request_id = @P2;
                   COMMIT;";
        self.change(sql, &[&id, &request, &user_id]).await
    }

    pub async fn remind(
        &self,
        by: NaiveDate,
        outbox: &Outbox,
        emails: impl FnOnce(&[WorkRequest]) -> Vec<Email> + Send,
    ) -> Result<(), WebError> {
        let sql = format!(
            "SET NOCOUNT ON;
             DECLARE @due TABLE (id INT PRIMARY KEY);
             UPDATE requests SET reminded_for = due OUTPUT INSERTED.id INTO @due
             WHERE status IN ('open', 'in_progress') AND due <= CONVERT(DATE, @P1, 23)
               AND (reminded_for IS NULL OR reminded_for <> due);
             {SELECT} WHERE r.id IN (SELECT id FROM @due) ORDER BY r.due, r.id;"
        );
        let mark_and_add = async {
            // Out of the pool: when it is closed without the commit, everything is undone.
            let mut client = Box::new(PooledConnection::take(self.client().await?));
            // Apart, because a query with values can't leave a transaction open.
            let begin = "SET XACT_ABORT ON; BEGIN TRANSACTION;";
            client.execute(begin, &[]).await.map_err(internal)?;
            let rows = client.query(sql, &[&by.to_string()]).await;
            let rows = rows.map_err(internal)?.into_first_result();
            let due: Vec<_> = rows.iter().map(request).collect::<Result<_, _>>()?;
            for email in emails(&due) {
                outbox.add_within(&mut *client, email).await?;
            }
            client.execute("COMMIT;", &[]).await.map_err(internal)
        };
        // Boxed for the same reason as `Query`.
        let done = tokio::time::timeout(FILE_TIME, Box::pin(mark_and_add)).await;
        done.map_err(|_| WebError::Busy("the reminders took too long".into()))?
            .map(drop)
    }

    pub async fn request_entries(&self, id: i32) -> Result<Vec<Entry>, WebError> {
        let sql = "SELECT e.user_id, u.name AS author, e.comment, e.text,
                          CONVERT(NVARCHAR(19), e.created_at, 126) + 'Z' AS created_at
                   FROM request_entries e JOIN users u ON u.id = e.user_id
                   WHERE e.request_id = @P1 ORDER BY e.id";
        let entry = |row| {
            Ok(Entry {
                user_id: column(row, "user_id")?,
                author: column(row, "author")?,
                comment: column(row, "comment")?,
                text: column(row, "text")?,
                created_at: column(row, "created_at")?,
            })
        };
        self.rows(sql, &[&id]).await?.iter().map(entry).collect()
    }
}

fn request(row: &Row) -> Result<WorkRequest, WebError> {
    let status: String = column(row, "status")?;
    let priority: i32 = column(row, "priority")?;
    let due: Option<String> = row.try_get("due").map_err(internal)?;
    Ok(WorkRequest {
        id: column(row, "id")?,
        title: column(row, "title")?,
        description: column(row, "description")?,
        status: Status::from_name(&status)
            .ok_or_else(|| internal(format!("unknown status {status}")))?,
        priority: Priority::from_number(priority)
            .ok_or_else(|| internal(format!("unknown priority {priority}")))?,
        category_id: row.try_get("category_id").map_err(internal)?,
        category: row.try_get("category").map_err(internal)?,
        due: due.map(|due| due.parse()).transpose().map_err(internal)?,
        created_by: column(row, "created_by")?,
        requester: column(row, "requester")?,
        assigned_to: row.try_get("assigned_to").map_err(internal)?,
        assignee: row.try_get("assignee").map_err(internal)?,
        created_at: column(row, "created_at")?,
        version: column(row, "version")?,
    })
}
