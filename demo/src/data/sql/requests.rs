use super::{Store, column, internal, like_pattern};
use crate::data::{Entry, PER_PAGE, Page, RequestFilter, Status, WorkRequest, bounds};
use mssql_rs::Row;
use zingy::WebError;

const SELECT: &str = "
    SELECT r.id, r.title, r.description, r.status, r.created_by, c.name AS requester,
           r.assigned_to, a.name AS assignee, r.version,
           CONVERT(NVARCHAR(19), r.created_at, 126) + 'Z' AS created_at
    FROM requests r
    JOIN users c ON c.id = r.created_by
    LEFT JOIN users a ON a.id = r.assigned_to";

const FILTER: &str = r"
    WHERE (r.title LIKE @P1 ESCAPE '\' OR r.description LIKE @P1 ESCAPE '\')
      AND (@P2 = '' OR r.status = @P2)
      AND (@P3 = 0 OR r.created_by = @P3)
      AND (@P4 = 0 OR r.assigned_to = @P4)";

impl Store {
    pub async fn list_requests(
        &self,
        filter: &RequestFilter,
        page: usize,
    ) -> Result<Page<WorkRequest>, WebError> {
        let pattern = like_pattern(&filter.text);
        let status = filter.status.map_or("", Status::name);
        let (created_by, assigned_to) = (
            filter.created_by.unwrap_or(0),
            filter.assigned_to.unwrap_or(0),
        );
        let sql = format!("SELECT COUNT_BIG(*) AS n FROM requests r {FILTER}");
        let count = self
            .rows(&sql, &[&pattern, &status, &created_by, &assigned_to])
            .await?;
        let count: i64 = column(count.first().ok_or(WebError::NotFound)?, "n")?;
        let (current, total) = bounds(count as usize, page);
        let skip = ((current - 1) * PER_PAGE) as i64;
        let sql = format!(
            "{SELECT} {FILTER} ORDER BY r.id DESC OFFSET @P5 ROWS FETCH NEXT @P6 ROWS ONLY"
        );
        let rows = self
            .rows(
                &sql,
                &[
                    &pattern,
                    &status,
                    &created_by,
                    &assigned_to,
                    &skip,
                    &(PER_PAGE as i64),
                ],
            )
            .await?;
        let rows = rows.iter().map(request).collect::<Result<_, _>>()?;
        Ok(Page {
            rows,
            current,
            total,
        })
    }

    pub async fn get_request(&self, id: i32) -> Result<WorkRequest, WebError> {
        let rows = self
            .rows(&format!("{SELECT} WHERE r.id = @P1"), &[&id])
            .await?;
        request(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create_request(
        &self,
        user_id: i32,
        title: &str,
        description: &str,
    ) -> Result<i32, WebError> {
        let sql = "INSERT INTO requests (created_by, title, description)
                   OUTPUT INSERTED.id VALUES (@P1, @P2, @P3)";
        let rows = self.rows(sql, &[&user_id, &title, &description]).await?;
        column(
            rows.first()
                .ok_or_else(|| internal("the request got no number"))?,
            "id",
        )
    }

    pub async fn handle_request(
        &self,
        r: &WorkRequest,
        user_id: i32,
        change: &str,
    ) -> Result<bool, WebError> {
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   UPDATE requests SET status = @P3, assigned_to = NULLIF(@P4, 0), version += 1
                   WHERE id = @P1 AND version = @P2;
                   IF @@ROWCOUNT = 1
                       INSERT INTO request_entries (request_id, user_id, comment, text)
                       VALUES (@P1, @P5, 0, @P6);
                   COMMIT;";
        let assigned_to = r.assigned_to.unwrap_or(0);
        let changed = self
            .execute(
                sql,
                &[
                    &r.id,
                    &r.version,
                    &r.status.name(),
                    &assigned_to,
                    &user_id,
                    &change,
                ],
            )
            .await?;
        Ok(changed > 0)
    }

    pub async fn comment_request(&self, id: i32, user_id: i32, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO request_entries (request_id, user_id, comment, text)
                   VALUES (@P1, @P2, 1, @P3)";
        self.change(sql, &[&id, &user_id, &text]).await
    }

    pub async fn request_entries(&self, id: i32) -> Result<Vec<Entry>, WebError> {
        let sql = "SELECT u.name AS author, e.comment, e.text,
                          CONVERT(NVARCHAR(19), e.created_at, 126) + 'Z' AS created_at
                   FROM request_entries e JOIN users u ON u.id = e.user_id
                   WHERE e.request_id = @P1 ORDER BY e.id";
        let entry = |row| {
            Ok(Entry {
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
    Ok(WorkRequest {
        id: column(row, "id")?,
        title: column(row, "title")?,
        description: column(row, "description")?,
        status: Status::from_name(&status)
            .ok_or_else(|| internal(format!("unknown status {status}")))?,
        created_by: column(row, "created_by")?,
        requester: column(row, "requester")?,
        assigned_to: row.try_get("assigned_to").map_err(internal)?,
        assignee: row.try_get("assignee").map_err(internal)?,
        created_at: column(row, "created_at")?,
        version: column(row, "version")?,
    })
}
