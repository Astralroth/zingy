//! The statements of the parts of Zingy that keep something, the same for every database.
//!
//! Moments are milliseconds since 1970, always of the clock of the database: it is the only one
//! that every copy of the application shares.

use crate::{Database, WebError};
use std::time::Duration;

/// A transaction of your application, for `Adding::within` of the jobs. It is made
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

fn busy(error: impl ToString) -> WebError {
    WebError::Busy(format!(
        "no connection to the database: {}",
        error.to_string()
    ))
}

/// A connection of the pool.
pub(crate) enum Pooled {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::pool::PoolConnection<sqlx::Postgres>),
    #[cfg(feature = "mysql")]
    MySql(sqlx::pool::PoolConnection<sqlx::MySql>),
    #[cfg(feature = "sqlserver")]
    SqlServer(Box<mssql_rs::PooledConnection>),
}

impl Pooled {
    pub async fn get(db: &Database) -> Result<Self, WebError> {
        Ok(match db {
            #[cfg(feature = "postgres")]
            Database::Postgres(pool) => Self::Postgres(pool.acquire().await.map_err(busy)?),
            #[cfg(feature = "mysql")]
            Database::MySql(pool) => Self::MySql(pool.acquire().await.map_err(busy)?),
            #[cfg(feature = "sqlserver")]
            Database::SqlServer(pool) => Self::SqlServer(Box::new(pool.get().await.map_err(busy)?)),
        })
    }

    pub fn connection(&mut self) -> Transaction<'_> {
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

/// A transaction that is undone unless [`Self::commit`] ends it, even if whoever asked for it
/// gives up halfway.
#[cfg(feature = "accounts")]
pub(crate) enum Open {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::Transaction<'static, sqlx::Postgres>),
    #[cfg(feature = "mysql")]
    MySql(sqlx::Transaction<'static, sqlx::MySql>),
    /// Taken out of the pool: when it is closed, the server undoes what was pending.
    #[cfg(feature = "sqlserver")]
    SqlServer(Box<mssql_rs::Client>),
}

#[cfg(feature = "accounts")]
impl Open {
    pub async fn begin(db: &Database) -> Result<Self, WebError> {
        Ok(match db {
            #[cfg(feature = "postgres")]
            Database::Postgres(pool) => Self::Postgres(pool.begin().await.map_err(busy)?),
            #[cfg(feature = "mysql")]
            Database::MySql(pool) => Self::MySql(pool.begin().await.map_err(busy)?),
            #[cfg(feature = "sqlserver")]
            Database::SqlServer(pool) => {
                let client = pool.get().await.map_err(busy)?;
                let mut client = Box::new(mssql_rs::PooledConnection::take(client));
                // Without XACT_ABORT, it would go on after some errors.
                let sql = "SET XACT_ABORT ON; BEGIN TRANSACTION;";
                client.execute(sql, &[]).await.map_err(busy)?;
                Self::SqlServer(client)
            }
        })
    }

    pub fn connection(&mut self) -> Transaction<'_> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(transaction) => (&mut **transaction).into(),
            #[cfg(feature = "mysql")]
            Self::MySql(transaction) => (&mut **transaction).into(),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => (&mut **client).into(),
        }
    }

    pub async fn commit(self) -> Result<(), WebError> {
        let result = match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(transaction) => transaction.commit().await.map_err(text),
            #[cfg(feature = "mysql")]
            Self::MySql(transaction) => transaction.commit().await.map_err(text),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(mut client) => {
                let result = client.execute("COMMIT;", &[]).await;
                drop(client.inner_mut().close_connection().await);
                result.map(drop).map_err(text)
            }
        };
        result.map_err(WebError::Internal)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Value<'a> {
    Text(&'a str),
    Number(i64),
}

use Value::{Number, Text};

fn text(error: impl ToString) -> String {
    error.to_string()
}

pub(crate) fn millis(duration: Duration) -> i64 {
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
    pub(crate) async fn change(&mut self, sql: &str, values: &[Value<'_>]) -> Result<u64, String> {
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

    /// Runs a query. Its columns are only texts and numbers of 64 bits, and never `NULL`.
    pub(crate) async fn rows(
        &mut self,
        sql: &str,
        values: &[Value<'_>],
    ) -> Result<Vec<Row>, String> {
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
                let rows = query.fetch_all(&mut **connection).await.map_err(text)?;
                Ok(rows.into_iter().map(Row::Postgres).collect())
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
                let rows = query.fetch_all(&mut **connection).await.map_err(text)?;
                Ok(rows.into_iter().map(Row::MySql).collect())
            }
            #[cfg(feature = "sqlserver")]
            Kind::SqlServer(client) => {
                let values = for_sql_server(values);
                let rows = client.query(sql, &values).await.map_err(text)?;
                let rows = rows.into_first_result().into_iter();
                Ok(rows.map(|row| Row::SqlServer(Box::new(row))).collect())
            }
        }
    }

    async fn number(&mut self, sql: &str, values: &[Value<'_>]) -> Result<i64, String> {
        let rows = match self.0 {
            #[cfg(feature = "mysql")]
            Kind::MySql(_) => {
                self.change(sql, values).await?;
                let last = "SELECT CAST(LAST_INSERT_ID() AS SIGNED) AS number";
                self.rows(last, &[]).await?
            }
            #[allow(unreachable_patterns)] // With only MySQL.
            _ => self.rows(sql, values).await?,
        };
        let row = rows.first().ok_or("the database returned no number")?;
        row.number("number")
    }
}

/// What a query returns, by the name of each column.
pub(crate) enum Row {
    #[cfg(feature = "postgres")]
    Postgres(sqlx::postgres::PgRow),
    #[cfg(feature = "mysql")]
    MySql(sqlx::mysql::MySqlRow),
    #[cfg(feature = "sqlserver")]
    SqlServer(Box<mssql_rs::Row>),
}

impl Row {
    pub fn text(&self, column: &str) -> Result<String, String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(row) => sqlx::Row::try_get(row, column).map_err(text),
            #[cfg(feature = "mysql")]
            Self::MySql(row) => sqlx::Row::try_get(row, column).map_err(text),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(row) => row.get(column).ok_or_else(|| missing(column)),
        }
    }

    pub fn number(&self, column: &str) -> Result<i64, String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres(row) => sqlx::Row::try_get(row, column).map_err(text),
            #[cfg(feature = "mysql")]
            Self::MySql(row) => sqlx::Row::try_get(row, column).map_err(text),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(row) => row.get(column).ok_or_else(|| missing(column)),
        }
    }
}

#[cfg(feature = "sqlserver")]
fn missing(column: &str) -> String {
    format!("the table of Zingy has no value in the column {column}")
}

#[cfg(feature = "sqlserver")]
fn for_sql_server<'a>(values: &'a [Value<'a>]) -> Vec<&'a dyn mssql_rs::ToSql> {
    let value = |value: &'a Value<'a>| match value {
        Text(value) => value as &dyn mssql_rs::ToSql,
        Number(value) => value as &dyn mssql_rs::ToSql,
    };
    values.iter().map(value).collect()
}

/// Whether the database gave up on a statement so that another could go on. It undoes all of it.
pub(crate) fn deadlock(error: &str) -> bool {
    // PostgreSQL says "deadlock detected", MySQL "Deadlock found", and SQL Server the number.
    error.contains("eadlock") || error.contains("Sql Error: 1205:")
}

/// Runs one statement and returns how many rows it changed.
pub(crate) async fn change(
    db: &Database,
    sql: &str,
    values: &[Value<'_>],
) -> Result<u64, WebError> {
    // What the drivers keep while they work is large.
    Box::pin(async {
        let mut tries = 0;
        loop {
            tries += 1;
            let mut pooled = Pooled::get(db).await?;
            match pooled.connection().change(sql, values).await {
                Err(error) if tries < 3 && deadlock(&error) => {}
                result => return result.map_err(WebError::Internal),
            }
        }
    })
    .await
}

/// Runs a statement that leaves a number in a row, whether it was there or not, and returns that
/// number. Nobody else can come in between.
///
/// It is the column `number` of what the statement returns. MySQL can't return it: there, the
/// statement gives it to `LAST_INSERT_ID`, which keeps it for its connection.
pub(crate) async fn number(
    db: &Database,
    sql: &str,
    values: &[Value<'_>],
) -> Result<i64, WebError> {
    // What the drivers keep while they work is large.
    Box::pin(async {
        let mut tries = 0;
        loop {
            tries += 1;
            let mut pooled = Pooled::get(db).await?;
            match pooled.connection().number(sql, values).await {
                Err(error) if tries < 3 && deadlock(&error) => {}
                result => return result.map_err(WebError::Internal),
            }
        }
    })
    .await
}

/// A database that never answers would stop whoever asks.
pub(crate) async fn limited<T>(
    limit: Duration,
    answer: impl Future<Output = Result<T, WebError>>,
) -> Result<T, WebError> {
    let answer = tokio::time::timeout(limit, Box::pin(answer)).await;
    answer.unwrap_or_else(|_| Err(WebError::Busy("the database doesn't answer".into())))
}
