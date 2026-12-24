//! The table of the jobs. What is written here is the same for every database, except for the
//! few statements that each one says in its own way.
//!
//! Moments are milliseconds since 1970, always of the clock of the database: it is the only one
//! that every copy of the application shares.

use crate::{Database, Migrations, WebError, migrations::Sql};
use std::time::Duration;

/// How the ids of what is repeated start, followed by its name: that way there is only one.
/// The others are hexadecimal, so they can't be the same.
pub(super) const EVERY: &str = "every ";

/// How many failed ones are listed.
const LISTED: usize = 1000;

/// While it waits, `due_at` is when it can be done. While someone does it, it is until when they
/// have it, and `taken_by` tells which time it was taken: whoever lost it can't touch it.
const TABLE: Sql = Sql {
    postgres: "CREATE TABLE zingy_jobs (
        id        VARCHAR(110) PRIMARY KEY,
        name      VARCHAR(100) NOT NULL,
        content   TEXT NOT NULL,
        due_at    BIGINT NOT NULL,
        failed_at BIGINT NOT NULL DEFAULT 0,
        attempts  BIGINT NOT NULL DEFAULT 0,
        taken_by  VARCHAR(64) NOT NULL DEFAULT '',
        error     VARCHAR(1000) NOT NULL DEFAULT ''
    );
    CREATE INDEX zingy_jobs_due ON zingy_jobs (failed_at, due_at);",
    // In one statement, so that it can't be left half done.
    mysql: "CREATE TABLE zingy_jobs (
        id        VARCHAR(110) PRIMARY KEY,
        name      VARCHAR(100) NOT NULL,
        content   LONGTEXT NOT NULL,
        due_at    BIGINT NOT NULL,
        failed_at BIGINT NOT NULL DEFAULT 0,
        attempts  BIGINT NOT NULL DEFAULT 0,
        taken_by  VARCHAR(64) NOT NULL DEFAULT '',
        error     VARCHAR(1000) NOT NULL DEFAULT '',
        INDEX zingy_jobs_due (failed_at, due_at)
    ) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_bin",
    // An emoji takes two places in its texts, so they are twice as long.
    sqlserver: "CREATE TABLE zingy_jobs (
        id        NVARCHAR(220) COLLATE Latin1_General_BIN2 PRIMARY KEY,
        name      NVARCHAR(200) COLLATE Latin1_General_BIN2 NOT NULL,
        content   NVARCHAR(MAX) NOT NULL,
        due_at    BIGINT NOT NULL,
        failed_at BIGINT NOT NULL DEFAULT 0,
        attempts  BIGINT NOT NULL DEFAULT 0,
        taken_by  VARCHAR(64) NOT NULL DEFAULT '',
        error     NVARCHAR(2000) NOT NULL DEFAULT ''
    );
    CREATE INDEX zingy_jobs_due ON zingy_jobs (failed_at, due_at);",
};

pub(super) async fn prepare(db: &Database) -> Result<(), WebError> {
    Migrations::of_zingy("jobs", &[("001_jobs", TABLE)])
        .run(db)
        .await
}

/// A transaction of your application, for [`Adding::within`](super::Adding::within). It is made
/// from the connection that has it open: `&mut *transaction` with sqlx, and `&mut *client` with
/// SQL Server.
pub struct Transaction<'a>(Kind<'a>);

enum Kind<'a> {
    #[cfg(feature = "postgres")]
    Postgres(&'a mut sqlx::PgConnection),
    #[cfg(feature = "mysql")]
    MySql(&'a mut sqlx::MySqlConnection),
    #[cfg(feature = "sqlserver")]
    SqlServer(&'a mut mssql_rs::Client),
}

#[cfg(feature = "postgres")]
impl<'a> From<&'a mut sqlx::PgConnection> for Transaction<'a> {
    fn from(connection: &'a mut sqlx::PgConnection) -> Self {
        Self(Kind::Postgres(connection))
    }
}

#[cfg(feature = "mysql")]
impl<'a> From<&'a mut sqlx::MySqlConnection> for Transaction<'a> {
    fn from(connection: &'a mut sqlx::MySqlConnection) -> Self {
        Self(Kind::MySql(connection))
    }
}

#[cfg(feature = "sqlserver")]
impl<'a> From<&'a mut mssql_rs::Client> for Transaction<'a> {
    fn from(client: &'a mut mssql_rs::Client) -> Self {
        Self(Kind::SqlServer(client))
    }
}

/// A connection of the pool.
enum Pooled {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::pool::PoolConnection<sqlx::Postgres>),
    #[cfg(feature = "mysql")]
    MySql(sqlx::pool::PoolConnection<sqlx::MySql>),
    #[cfg(feature = "sqlserver")]
    SqlServer(Box<mssql_rs::PooledConnection>),
}

impl Pooled {
    async fn get(db: &Database) -> Result<Self, WebError> {
        fn busy(error: impl ToString) -> WebError {
            WebError::Busy(format!(
                "no connection to the database: {}",
                error.to_string()
            ))
        }
        Ok(match db {
            #[cfg(feature = "postgres")]
            Database::Postgres(pool) => Self::Postgres(pool.acquire().await.map_err(busy)?),
            #[cfg(feature = "mysql")]
            Database::MySql(pool) => Self::MySql(pool.acquire().await.map_err(busy)?),
            #[cfg(feature = "sqlserver")]
            Database::SqlServer(pool) => Self::SqlServer(Box::new(pool.get().await.map_err(busy)?)),
        })
    }

    fn connection(&mut self) -> Transaction<'_> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(connection) => (&mut **connection).into(),
            #[cfg(feature = "mysql")]
            Self::MySql(connection) => (&mut **connection).into(),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => (&mut ***client).into(),
        }
    }
}

#[derive(Clone, Copy)]
enum Value<'a> {
    Text(&'a str),
    Number(i64),
}

use Value::{Number, Text};

/// What every query here returns.
pub(super) struct Row {
    pub id: String,
    pub name: String,
    pub text: String,
    pub number: i64,
}

fn text(error: impl ToString) -> String {
    error.to_string()
}

fn millis(duration: Duration) -> i64 {
    // Thousands of years: adding it to any moment still fits.
    duration.as_millis().min(1 << 50) as i64
}

impl Transaction<'_> {
    /// The statement as each database wants it. Its values are `@P1`, `@P2`… in order and once
    /// each, and `{now}` is the current moment.
    fn sql(&self, sql: &str, values: usize) -> String {
        // The last ones first: `@P1` is also the start of `@P10`.
        let numbered = |sql: String, sign: fn(usize) -> String| {
            (1..=values)
                .rev()
                .fold(sql, |sql, i| sql.replace(&format!("@P{i}"), &sign(i)))
        };
        match self.0 {
            #[cfg(feature = "postgres")]
            Kind::Postgres(_) => numbered(
                sql.replace(
                    "{now}",
                    "CAST(EXTRACT(EPOCH FROM statement_timestamp()) * 1000 AS BIGINT)",
                ),
                |i| format!("${i}"),
            ),
            #[cfg(feature = "mysql")]
            Kind::MySql(_) => numbered(
                sql.replace(
                    "{now}",
                    "(TIMESTAMPDIFF(MICROSECOND, '1970-01-01', UTC_TIMESTAMP(3)) DIV 1000)",
                ),
                |_| "?".into(),
            ),
            #[cfg(feature = "sqlserver")]
            Kind::SqlServer(_) => numbered(
                sql.replace(
                    "{now}",
                    "DATEDIFF_BIG(MILLISECOND, '1970-01-01', SYSUTCDATETIME())",
                ),
                |i| format!("@P{i}"),
            ),
        }
    }

    /// Runs a statement and returns how many rows it changed.
    async fn change(&mut self, sql: &str, values: &[Value<'_>]) -> Result<u64, String> {
        let sql = self.sql(sql, values.len());
        match &mut self.0 {
            #[cfg(feature = "postgres")]
            Kind::Postgres(connection) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
                for value in values {
                    query = match *value {
                        Text(value) => query.bind(value),
                        Number(value) => query.bind(value),
                    };
                }
                let result = query.execute(&mut **connection).await.map_err(text)?;
                Ok(result.rows_affected())
            }
            #[cfg(feature = "mysql")]
            Kind::MySql(connection) => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
                for value in values {
                    query = match *value {
                        Text(value) => query.bind(value),
                        Number(value) => query.bind(value),
                    };
                }
                let result = query.execute(&mut **connection).await.map_err(text)?;
                Ok(result.rows_affected())
            }
            #[cfg(feature = "sqlserver")]
            Kind::SqlServer(client) => {
                let values = for_sql_server(values);
                let result = client.execute(sql, &values).await.map_err(text)?;
                Ok(result.total())
            }
        }
    }

    /// Runs a query with the columns `id`, `name`, `text` and `number`, in that order.
    async fn rows(&mut self, sql: &str, values: &[Value<'_>]) -> Result<Vec<Row>, String> {
        #[cfg(any(feature = "postgres", feature = "mysql"))]
        let from_tuple = |(id, name, text, number)| Row {
            id,
            name,
            text,
            number,
        };
        let sql = self.sql(sql, values.len());
        match &mut self.0 {
            #[cfg(feature = "postgres")]
            Kind::Postgres(connection) => {
                let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql));
                for value in values {
                    query = match *value {
                        Text(value) => query.bind(value),
                        Number(value) => query.bind(value),
                    };
                }
                let rows = query.fetch_all(&mut **connection).await.map_err(text)?;
                Ok(rows.into_iter().map(from_tuple).collect())
            }
            #[cfg(feature = "mysql")]
            Kind::MySql(connection) => {
                let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql));
                for value in values {
                    query = match *value {
                        Text(value) => query.bind(value),
                        Number(value) => query.bind(value),
                    };
                }
                let rows = query.fetch_all(&mut **connection).await.map_err(text)?;
                Ok(rows.into_iter().map(from_tuple).collect())
            }
            #[cfg(feature = "sqlserver")]
            Kind::SqlServer(client) => {
                let values = for_sql_server(values);
                let rows = client.query(sql, &values).await.map_err(text)?;
                let read = |row: &mssql_rs::Row| {
                    Some(Row {
                        id: row.get("id")?,
                        name: row.get("name")?,
                        text: row.get("text")?,
                        number: row.get("number")?,
                    })
                };
                let rows: Option<_> = rows.into_first_result().iter().map(read).collect();
                rows.ok_or_else(|| "the table zingy_jobs has other columns".into())
            }
        }
    }

    /// Creates what is repeated, unless it is already there.
    fn insert_if_new(&self) -> &'static str {
        match self.0 {
            #[cfg(feature = "postgres")]
            Kind::Postgres(_) => {
                "INSERT INTO zingy_jobs (id, name, content, due_at)
                 VALUES (@P1, @P2, 'null', {now}) ON CONFLICT (id) DO NOTHING"
            }
            #[cfg(feature = "mysql")]
            Kind::MySql(_) => {
                "INSERT INTO zingy_jobs (id, name, content, due_at)
                 VALUES (@P1, @P2, 'null', {now}) ON DUPLICATE KEY UPDATE id = id"
            }
            #[cfg(feature = "sqlserver")]
            Kind::SqlServer(_) => {
                "INSERT INTO zingy_jobs (id, name, content, due_at)
                 SELECT new.id, new.name, 'null', {now}
                 FROM (SELECT @P1 AS id, @P2 AS name) AS new
                 WHERE NOT EXISTS (SELECT 1 FROM zingy_jobs WITH (UPDLOCK, HOLDLOCK)
                                   WHERE zingy_jobs.id = new.id)"
            }
        }
    }
}

#[cfg(feature = "sqlserver")]
fn for_sql_server<'a>(values: &'a [Value<'a>]) -> Vec<&'a dyn mssql_rs::ToSql> {
    let value = |value: &'a Value<'a>| match value {
        Text(value) => value as &dyn mssql_rs::ToSql,
        Number(value) => value as &dyn mssql_rs::ToSql,
    };
    values.iter().map(value).collect()
}

/// `@P2, @P3`: the places of so many values, starting at that number.
fn places(first: usize, count: usize) -> String {
    let places: Vec<_> = (first..first + count).map(|i| format!("@P{i}")).collect();
    places.join(", ")
}

async fn change(db: &Database, sql: &str, values: &[Value<'_>]) -> Result<u64, WebError> {
    // What the drivers keep while they work is large.
    Box::pin(async {
        let mut pooled = Pooled::get(db).await?;
        let result = pooled.connection().change(sql, values).await;
        result.map_err(WebError::Internal)
    })
    .await
}

/// When a job has to be done.
#[derive(Clone, Copy)]
pub(super) enum Due {
    After(Duration),
    /// Since 1970.
    At(Duration),
}

pub(super) async fn add(
    db: &Database,
    within: Option<Transaction<'_>>,
    [id, name, content]: [&str; 3],
    due: Due,
) -> Result<(), WebError> {
    let (due, moment) = match due {
        Due::After(wait) => ("{now} + @P4", millis(wait)),
        Due::At(moment) => ("@P4", millis(moment)),
    };
    let sql =
        format!("INSERT INTO zingy_jobs (id, name, content, due_at) VALUES (@P1, @P2, @P3, {due})");
    let values = [Text(id), Text(name), Text(content), Number(moment)];
    match within {
        Some(mut transaction) => {
            let result = transaction.change(&sql, &values).await;
            result.map(drop).map_err(WebError::Internal)
        }
        None => change(db, &sql, &values).await.map(drop),
    }
}

/// Creates what is repeated, or brings it forward if it used to be done less often.
pub(super) async fn repeat(db: &Database, name: &str, period: Duration) -> Result<(), WebError> {
    let id = format!("{EVERY}{name}");
    let mut pooled = Pooled::get(db).await?;
    let mut connection = pooled.connection();
    let insert = connection.insert_if_new();
    let result = connection.change(insert, &[Text(&id), Text(name)]).await;
    result.map_err(WebError::Internal)?;
    let sql = "UPDATE zingy_jobs SET due_at = {now} + @P1, failed_at = 0
               WHERE id = @P2 AND taken_by = '' AND (due_at > {now} + @P3 OR failed_at <> 0)";
    let period = Number(millis(period));
    let result = connection.change(sql, &[period, Text(&id), period]).await;
    result.map(drop).map_err(WebError::Internal)
}

/// Takes up to that many of the ones that are due, for as long as `lease`. Each job is given to
/// only one: what someone else is taking at the same moment is skipped, without waiting.
pub(super) async fn take(
    db: &Database,
    names: &[&str],
    count: usize,
    token: &str,
    lease: Duration,
) -> Result<Vec<Row>, WebError> {
    if names.is_empty() || count == 0 {
        return Ok(Vec::new());
    }
    let count = Number(count as i64);
    let lease = Number(millis(lease));
    let names = names.iter().map(|name| Text(name));
    match Pooled::get(db).await? {
        #[cfg(feature = "postgres")]
        mut pooled @ Pooled::Postgres(_) => {
            let sql = format!(
                "WITH next AS (
                     SELECT id FROM zingy_jobs
                     WHERE failed_at = 0 AND due_at <= {{now}} AND name IN ({})
                     ORDER BY due_at LIMIT @P1 FOR UPDATE SKIP LOCKED
                 )
                 UPDATE zingy_jobs AS job
                 SET due_at = {{now}} + @P2, taken_by = @P3, attempts = job.attempts + 1
                 FROM next WHERE job.id = next.id
                 RETURNING job.id, job.name, job.content AS text, job.attempts AS number",
                places(4, names.len())
            );
            let values: Vec<_> = [count, lease, Text(token)]
                .into_iter()
                .chain(names)
                .collect();
            let rows = pooled.connection().rows(&sql, &values).await;
            rows.map_err(WebError::Internal)
        }
        #[cfg(feature = "sqlserver")]
        mut pooled @ Pooled::SqlServer(_) => {
            // READCOMMITTEDLOCK, because READPAST needs it in the databases that read versions
            // of the rows (READ_COMMITTED_SNAPSHOT).
            let sql = format!(
                "WITH next AS (
                     SELECT TOP (@P1) * FROM zingy_jobs
                         WITH (ROWLOCK, UPDLOCK, READPAST, READCOMMITTEDLOCK)
                     WHERE failed_at = 0 AND due_at <= {{now}} AND name IN ({})
                     ORDER BY due_at
                 )
                 UPDATE next
                 SET due_at = {{now}} + @P2, taken_by = @P3, attempts = attempts + 1
                 OUTPUT inserted.id, inserted.name, inserted.content AS text,
                     inserted.attempts AS number",
                places(4, names.len())
            );
            let values: Vec<_> = [count, lease, Text(token)]
                .into_iter()
                .chain(names)
                .collect();
            let rows = pooled.connection().rows(&sql, &values).await;
            rows.map_err(WebError::Internal)
        }
        #[cfg(feature = "mysql")]
        Pooled::MySql(mut connection) => {
            use sqlx::Connection as _;
            let internal = |error: sqlx::Error| WebError::Internal(error.to_string());
            // Only for the next transaction. As usual, it would also lock the gaps between the
            // rows, where the others add theirs.
            sqlx::raw_sql("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
                .execute(&mut *connection)
                .await
                .map_err(internal)?;
            let mut transaction = connection.begin().await.map_err(internal)?;
            let sql = format!(
                "SELECT id, name, content AS text, attempts AS number FROM zingy_jobs
                 WHERE failed_at = 0 AND due_at <= {{now}} AND name IN ({})
                 ORDER BY due_at LIMIT @P{} FOR UPDATE SKIP LOCKED",
                places(1, names.len()),
                names.len() + 1
            );
            let values: Vec<_> = names.chain([count]).collect();
            let rows = Transaction::from(&mut *transaction)
                .rows(&sql, &values)
                .await;
            let mut rows = rows.map_err(WebError::Internal)?;
            for row in &mut rows {
                let sql = "UPDATE zingy_jobs
                           SET due_at = {now} + @P1, taken_by = @P2, attempts = attempts + 1
                           WHERE id = @P3";
                let values = [lease, Text(token), Text(&row.id)];
                let mut connection = Transaction::from(&mut *transaction);
                let result = connection.change(sql, &values).await;
                result.map_err(WebError::Internal)?;
                row.number += 1;
            }
            transaction.commit().await.map_err(internal)?;
            Ok(rows)
        }
    }
}

/// What becomes of a job once it has been taken.
pub(super) enum End {
    /// Still being done: nobody else can take it for this long.
    Renew(Duration),
    Done,
    /// It is done again after a while.
    Again {
        wait: Duration,
        attempts: i64,
        error: String,
    },
    Failed(String),
}

/// Returns `false` if it was no longer of whoever took it with this token.
pub(super) async fn end(db: &Database, id: &str, token: &str, end: &End) -> Result<bool, WebError> {
    let (id, token) = (Text(id), Text(token));
    let changed = match end {
        End::Renew(lease) => {
            let sql =
                "UPDATE zingy_jobs SET due_at = {now} + @P1 WHERE id = @P2 AND taken_by = @P3";
            change(db, sql, &[Number(millis(*lease)), id, token]).await
        }
        End::Done => {
            let sql = "DELETE FROM zingy_jobs WHERE id = @P1 AND taken_by = @P2";
            change(db, sql, &[id, token]).await
        }
        End::Again {
            wait,
            attempts,
            error,
        } => {
            let sql = "UPDATE zingy_jobs
                       SET due_at = {now} + @P1, attempts = @P2, error = @P3, taken_by = ''
                       WHERE id = @P4 AND taken_by = @P5";
            let (wait, attempts) = (Number(millis(*wait)), Number(*attempts));
            change(db, sql, &[wait, attempts, Text(error), id, token]).await
        }
        End::Failed(error) => {
            let sql = "UPDATE zingy_jobs SET failed_at = {now}, error = @P1, taken_by = ''
                       WHERE id = @P2 AND taken_by = @P3";
            change(db, sql, &[Text(error), id, token]).await
        }
    };
    changed.map(|changed| changed > 0)
}

/// The names that nobody here knows, with how many are due. What is repeated doesn't count: it
/// keeps nothing, so nothing is lost with it.
pub(super) async fn unknown(db: &Database, names: &[&str]) -> Result<Vec<Row>, WebError> {
    let known = match names.len() {
        0 => String::new(),
        count => format!("AND name NOT IN ({})", places(1, count)),
    };
    let sql = format!(
        "SELECT name AS id, name, '' AS text, CAST(COUNT(*) AS {}) AS number FROM zingy_jobs
         WHERE failed_at = 0 AND due_at <= {{now}} AND id NOT LIKE '{EVERY}%' {known}
         GROUP BY name",
        match db {
            #[cfg(feature = "mysql")]
            Database::MySql(_) => "SIGNED",
            #[allow(unreachable_patterns)] // With only MySQL.
            _ => "BIGINT",
        }
    );
    let names: Vec<_> = names.iter().map(|name| Text(name)).collect();
    let mut pooled = Pooled::get(db).await?;
    let rows = pooled.connection().rows(&sql, &names).await;
    rows.map_err(WebError::Internal)
}

/// The last ones that failed, the latest first.
pub(super) async fn failed(db: &Database) -> Result<Vec<Row>, WebError> {
    let (top, limit) = match db {
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(_) => (format!("TOP ({LISTED})"), String::new()),
        #[allow(unreachable_patterns)] // With only SQL Server.
        _ => (String::new(), format!("LIMIT {LISTED}")),
    };
    let sql = format!(
        "SELECT {top} id, name, error AS text, failed_at AS number FROM zingy_jobs
         WHERE failed_at <> 0 ORDER BY failed_at DESC {limit}"
    );
    Box::pin(async {
        let mut pooled = Pooled::get(db).await?;
        let rows = pooled.connection().rows(&sql, &[]).await;
        rows.map_err(WebError::Internal)
    })
    .await
}

fn found(changed: u64) -> Result<(), WebError> {
    if changed == 0 {
        return Err(WebError::NotFound);
    }
    Ok(())
}

pub(super) async fn retry(db: &Database, id: &str) -> Result<(), WebError> {
    let sql = "UPDATE zingy_jobs SET failed_at = 0, due_at = {now}, attempts = 0
               WHERE id = @P1 AND failed_at <> 0";
    found(change(db, sql, &[Text(id)]).await?)
}

pub(super) async fn discard(db: &Database, id: &str) -> Result<(), WebError> {
    let sql = "DELETE FROM zingy_jobs WHERE id = @P1 AND failed_at <> 0";
    found(change(db, sql, &[Text(id)]).await?)
}
