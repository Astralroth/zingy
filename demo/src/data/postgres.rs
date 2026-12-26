//! Data kept in PostgreSQL, through `sqlx`.

mod requests;

use super::common::{FILE_TIME, QUERY_TIME, customer_order, like_pattern};
use super::{
    Activity, ActivityFilter, Customer, CustomerOrder, Emails, PER_PAGE, Page, Role, Settings,
    User, UserSaved, bounds,
};
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use sqlx::{
    AssertSqlSafe, Connection, PgConnection, PgPool, Row,
    postgres::{PgConnectOptions, PgPoolOptions, PgRow, PgSslMode},
};
use std::{pin::Pin, time::Duration};
use zingy::WebError;

/// Applied in order, once each. Never edit one that has already run: add another.
const MIGRATIONS: [(&str, &str); 3] = [
    (
        "001_tables",
        include_str!("../../migrations/postgres/001_tables.sql"),
    ),
    (
        SAMPLE,
        include_str!("../../migrations/postgres/002_sample_customers.sql"),
    ),
    (
        "003_setup_links",
        include_str!("../../migrations/postgres/003_setup_links.sql"),
    ),
];

/// The only optional one.
const SAMPLE: &str = "002_sample_customers";

/// Every user of the application has to choose the same number.
const MIGRATIONS_LOCK: i64 = 7_249_610_233;

impl Settings {
    fn options(&self, database: &str) -> PgConnectOptions {
        let (user, password) = self.login.as_ref().map_or(("", ""), |(u, p)| (u, p));
        PgConnectOptions::new_without_pgpass()
            .host(&self.host)
            .port(self.port.unwrap_or(5432))
            .database(database)
            .username(user)
            .password(password)
            .application_name("zingy-demo")
            // So that the server also gives up on what nobody waits for any more.
            .options([("statement_timeout", FILE_TIME.as_millis().to_string())])
            .ssl_mode(if self.is_here() {
                // The connection never leaves this computer.
                PgSslMode::Prefer
            } else if self.trust_cert {
                PgSslMode::Require
            } else {
                PgSslMode::VerifyFull
            })
    }
}

/// What a query is given.
#[derive(Clone, Copy)]
enum Value<'a> {
    Int(Option<i32>),
    Long(i64),
    Bool(bool),
    Text(Option<&'a str>),
    Bytes(&'a [u8]),
    Day(Option<NaiveDate>),
    Time(Option<DateTime<Utc>>),
    Numbers(&'a [i32]),
    Texts(&'a [String]),
}

/// A statement and its values.
type Step<'a> = (&'a str, &'a [Value<'a>]);

/// Something in progress in the database. Without the box, the ones of a whole request
/// would add up on the stack.
type Query<'a> = Pin<Box<dyn Future<Output = Result<Vec<PgRow>, WebError>> + Send + 'a>>;

#[derive(Clone)]
pub struct Store(PgPool);

impl Store {
    pub async fn connect(settings: &Settings) -> Result<Self, String> {
        let options = settings.options(&settings.database);
        let missing = match PgConnection::connect_with(&options).await {
            Ok(connection) => {
                let _ = connection.close().await;
                false
            }
            Err(error) if code(&error).as_deref() == Some("3D000") => true,
            Err(error) => return Err(format!("can't connect: {error}")),
        };
        if missing {
            // On a real server the database is created by whoever manages it.
            if !settings.is_here() && !cfg!(test) {
                return Err(format!("the database {} doesn't exist", settings.database));
            }
            create_database(settings)
                .await
                .map_err(|e| format!("can't create the database: {e}"))?;
        }
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(10))
            .connect_with(options)
            .await
            .map_err(|e| format!("can't connect: {e}"))?;
        migrate(&pool, settings.sample_data)
            .await
            .map_err(|e| format!("can't update the tables: {e}"))?;
        Ok(Self(pool))
    }

    pub fn for_zingy(&self) -> zingy::Database {
        self.0.clone().into()
    }

    /// Runs one statement and returns its rows. It can run more than once, as
    /// [`try_again`] says.
    fn rows<'a>(&'a self, sql: &'a str, values: &'a [Value<'a>]) -> Query<'a> {
        Box::pin(async move { self.steps(QUERY_TIME, &[(sql, values)]).await })
    }

    /// Runs several statements, all or none, and returns the rows of the last one. Each one
    /// sees what others saved before it, so one that locks goes first and on its own.
    fn steps<'a>(&'a self, limit: Duration, steps: &'a [Step<'a>]) -> Query<'a> {
        Box::pin(async move {
            let mut attempt = 1;
            loop {
                let mut client =
                    self.0.acquire().await.map_err(|e| {
                        WebError::Busy(format!("no connection to the database: {e}"))
                    })?;
                match tokio::time::timeout(limit, run(&mut client, steps)).await {
                    Ok(Err(error)) if try_again(&error, attempt) => attempt += 1,
                    Ok(result) => return result.map_err(internal),
                    Err(_) => {
                        // It is still busy with the query: nobody else can use it.
                        drop(client.detach());
                        return Err(WebError::Busy("the query took too long".into()));
                    }
                }
            }
        })
    }

    /// Runs a statement that returns what it changed, and fails if it was nothing.
    async fn change(&self, sql: &str, values: &[Value<'_>]) -> Result<(), WebError> {
        if self.rows(sql, values).await?.is_empty() {
            Err(WebError::NotFound)
        } else {
            Ok(())
        }
    }

    pub async fn ping(&self) -> Result<(), WebError> {
        self.rows("SELECT 1", &[]).await.map(drop)
    }

    pub async fn search(
        &self,
        text: &str,
        order: CustomerOrder,
        page: usize,
    ) -> Result<Page<Customer>, WebError> {
        let pattern = like_pattern(text);
        let sql = "SELECT COUNT(*) AS n FROM customers WHERE name ILIKE $1 OR email ILIKE $1";
        let count = count(&self.rows(sql, &[pattern.as_str().into()]).await?)?;
        let (current, total) = bounds(count, page);
        let sql = format!(
            "SELECT id, name, email, active, version FROM customers
             WHERE name ILIKE $1 OR email ILIKE $1
             ORDER BY {} LIMIT $2 OFFSET $3",
            customer_order(order)
        );
        let (take, skip) = page_of(current);
        let rows = self
            .rows(&sql, &[pattern.as_str().into(), take, skip])
            .await?;
        Ok(Page {
            rows: rows.iter().map(customer).collect::<Result<_, _>>()?,
            current,
            total,
        })
    }

    pub async fn record_activity(&self, user_id: i32, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO activity (user_id, text) VALUES ($1, $2) RETURNING id";
        self.change(sql, &[user_id.into(), text.into()]).await
    }

    pub async fn list_activity(
        &self,
        filter: &ActivityFilter,
        page: usize,
    ) -> Result<Page<Activity>, WebError> {
        const FROM: &str = "FROM activity a JOIN users u ON u.id = a.user_id
            WHERE (a.text ILIKE $1 OR u.name ILIKE $1)
              AND ($2::timestamptz IS NULL OR a.created_at >= $2)
              AND ($3::timestamptz IS NULL OR a.created_at < $3)";
        let time = |time: Option<NaiveDateTime>| Value::Time(time.map(|time| time.and_utc()));
        let pattern = like_pattern(&filter.text);
        let (since, until) = (time(filter.since), time(filter.until));
        let sql = format!("SELECT COUNT(*) AS n {FROM}");
        let values = [pattern.as_str().into(), since, until];
        let count = count(&self.rows(&sql, &values).await?)?;
        let (current, total) = bounds(count, page);
        let sql = format!(
            "SELECT u.name AS author, a.text, a.created_at
             {FROM} ORDER BY a.id DESC LIMIT $4 OFFSET $5"
        );
        let (take, skip) = page_of(current);
        let activity = |row| {
            Ok(Activity {
                author: column(row, "author")?,
                text: column(row, "text")?,
                created_at: time_of(row, "created_at")?,
            })
        };
        let values = [pattern.as_str().into(), since, until, take, skip];
        let rows = self.rows(&sql, &values).await?;
        Ok(Page {
            rows: rows.iter().map(activity).collect::<Result<_, WebError>>()?,
            current,
            total,
        })
    }

    pub async fn get(&self, id: i32) -> Result<Customer, WebError> {
        let sql = "SELECT id, name, email, active, version FROM customers WHERE id = $1";
        let rows = self.rows(sql, &[id.into()]).await?;
        customer(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create(&self, name: &str, email: &str, active: bool) -> Result<(), WebError> {
        let sql = "INSERT INTO customers (name, email, active) VALUES ($1, $2, $3) RETURNING id";
        self.change(sql, &[name.into(), email.into(), active.into()])
            .await
    }

    pub async fn update(&self, c: Customer) -> Result<bool, WebError> {
        let sql = "UPDATE customers SET name = $2, email = $3, active = $4, version = version + 1
                   WHERE id = $1 AND version = $5 RETURNING id";
        let (name, email) = (c.name.as_str().into(), c.email.as_str().into());
        let values = [c.id.into(), name, email, c.active.into(), c.version.into()];
        Ok(!self.rows(sql, &values).await?.is_empty())
    }

    pub async fn delete(&self, id: i32) -> Result<(), WebError> {
        let sql = "DELETE FROM customers WHERE id = $1 RETURNING id";
        self.change(sql, &[id.into()]).await
    }

    pub async fn import(&self, all: &[(String, String)]) -> Result<usize, WebError> {
        // The lock keeps two people from importing the same ones at once.
        let sql = "INSERT INTO customers (name, email, active)
                   SELECT v.name, v.email, TRUE
                   FROM unnest($1::text[], $2::text[]) AS v (name, email)
                   WHERE NOT EXISTS (SELECT 1 FROM customers c WHERE fold(c.email) = fold(v.email))
                   RETURNING id";
        let (names, emails): (Vec<_>, Vec<_>) = all.iter().cloned().unzip();
        let values = [Value::Texts(&names), Value::Texts(&emails)];
        let steps: [Step; 2] = [(LOCK_CUSTOMERS, &[]), (sql, &values)];
        Ok(self.steps(QUERY_TIME, &steps).await?.len())
    }

    pub async fn delete_several(&self, ids: &[i32]) -> Result<Vec<String>, WebError> {
        let sql = "DELETE FROM customers WHERE id = ANY($1) RETURNING name";
        let rows = self.rows(sql, &[Value::Numbers(ids)]).await?;
        rows.iter().map(|row| column(row, "name")).collect()
    }

    pub async fn has_users(&self) -> Result<bool, WebError> {
        let rows = self.rows("SELECT id FROM users LIMIT 1", &[]).await?;
        Ok(!rows.is_empty())
    }

    pub async fn create_setup_link(
        &self,
        digest: &[u8],
        duration: Duration,
    ) -> Result<(), WebError> {
        let values = [digest.into(), seconds(duration)];
        let steps: [Step; 2] = [
            ("DELETE FROM setup_links WHERE expires_at <= now()", &[]),
            (
                "INSERT INTO setup_links (digest, expires_at)
                 VALUES ($1, now() + $2 * interval '1 second')",
                &values,
            ),
        ];
        self.steps(QUERY_TIME, &steps).await.map(drop)
    }

    pub async fn is_setup_link(&self, digest: &[u8]) -> Result<bool, WebError> {
        let sql = "SELECT 1 FROM setup_links WHERE digest = $1 AND expires_at > now()";
        Ok(!self.rows(sql, &[digest.into()]).await?.is_empty())
    }

    pub async fn create_first_user(
        &self,
        name: &str,
        email: &str,
        hash: &str,
    ) -> Result<bool, WebError> {
        // The lock keeps two simultaneous requests from both being the first.
        let sql = "INSERT INTO users (name, email, password_hash, role)
                   SELECT $1, $2, $3, 'admin'
                   WHERE NOT EXISTS (SELECT 1 FROM users) RETURNING id";
        let values = [name.into(), email.into(), hash.into()];
        let steps: [Step; 2] = [(LOCK_USERS, &[]), (sql, &values)];
        Ok(!self.steps(QUERY_TIME, &steps).await?.is_empty())
    }

    pub async fn create_user(
        &self,
        name: &str,
        email: &str,
        role: Role,
    ) -> Result<Option<i32>, WebError> {
        let sql = "INSERT INTO users (name, email, password_hash, role) VALUES ($1, $2, '', $3)
                   ON CONFLICT (fold(email)) DO NOTHING RETURNING id";
        let values = [name.into(), email.into(), role.name().into()];
        let rows = self.rows(sql, &values).await?;
        rows.first().map(|row| column(row, "id")).transpose()
    }

    pub async fn list_users(&self) -> Result<Vec<User>, WebError> {
        let sql = "SELECT * FROM users ORDER BY name, id";
        self.rows(sql, &[]).await?.iter().map(user).collect()
    }

    pub async fn get_user(&self, id: i32) -> Result<User, WebError> {
        let sql = "SELECT * FROM users WHERE id = $1";
        let rows = self.rows(sql, &[id.into()]).await?;
        user(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn update_user(&self, user: &User) -> Result<UserSaved, WebError> {
        // The lock keeps two administrators from removing each other at once.
        let sql = "WITH found AS (
                       SELECT max(version) FILTER (WHERE id = $1) AS version,
                              count(*) FILTER (WHERE id <> $1 AND fold(email) = fold($3)) AS taken,
                              count(*) FILTER (WHERE id <> $1 AND role = 'admin' AND active) AS admins
                       FROM users
                   ), answer AS (
                       SELECT CASE
                           WHEN version IS NULL THEN 'missing'
                           WHEN version <> $6 THEN 'outdated'
                           WHEN taken > 0 THEN 'taken'
                           WHEN admins = 0 AND ($4 <> 'admin' OR NOT $5) THEN 'last'
                           ELSE 'yes' END AS result
                       FROM found
                   ), saved AS (
                       UPDATE users SET name = $2, email = $3, role = $4, active = $5,
                                        version = version + 1
                       WHERE id = $1 AND (SELECT result FROM answer) = 'yes'
                       RETURNING id, active
                   ), closed AS (
                       DELETE FROM sessions
                       WHERE user_id IN (SELECT id FROM saved WHERE NOT active)
                   ), unlinked AS (
                       DELETE FROM password_links
                       WHERE user_id IN (SELECT id FROM saved WHERE NOT active)
                   )
                   SELECT result FROM answer";
        let values = [
            user.id.into(),
            user.name.as_str().into(),
            user.email.as_str().into(),
            user.role.name().into(),
            user.active.into(),
            user.version.into(),
        ];
        let steps: [Step; 2] = [(LOCK_USERS, &[]), (sql, &values)];
        let rows = self.steps(QUERY_TIME, &steps).await?;
        let result: String = column(rows.first().ok_or(WebError::NotFound)?, "result")?;
        match result.as_str() {
            "yes" => Ok(UserSaved::Yes),
            "outdated" => Ok(UserSaved::Outdated),
            "taken" => Ok(UserSaved::EmailTaken),
            "last" => Ok(UserSaved::LastAdmin),
            _ => Err(WebError::NotFound),
        }
    }

    pub async fn set_emails(&self, user_id: i32, emails: Emails) -> Result<(), WebError> {
        let sql = "UPDATE users SET emails = $2, emails_new = $3, emails_due = $4
                   WHERE id = $1 RETURNING id";
        let Emails { changes, new, due } = emails;
        self.change(
            sql,
            &[user_id.into(), changes.into(), new.into(), due.into()],
        )
        .await
    }

    pub async fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        let sql = "SELECT * FROM users WHERE fold(email) = fold($1)";
        let rows = self.rows(sql, &[email.into()]).await?;
        rows.first()
            .map(|row| Ok((user(row)?, column(row, "password_hash")?)))
            .transpose()
    }

    pub async fn set_password(
        &self,
        user_id: i32,
        hash: &str,
        keep: &[u8],
    ) -> Result<(), WebError> {
        let id = user_id.into();
        let steps: [Step; 3] = [
            (
                "UPDATE users SET password_hash = $2 WHERE id = $1",
                &[id, hash.into()],
            ),
            (
                "DELETE FROM sessions WHERE user_id = $1 AND digest <> $2",
                &[id, keep.into()],
            ),
            ("DELETE FROM password_links WHERE user_id = $1", &[id]),
        ];
        self.steps(QUERY_TIME, &steps).await.map(drop)
    }

    pub async fn create_password_link(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        let values = [digest.into(), user_id.into(), seconds(duration)];
        let steps: [Step; 2] = [
            ("DELETE FROM password_links WHERE expires_at <= now()", &[]),
            (
                "INSERT INTO password_links (digest, user_id, expires_at)
                 VALUES ($1, $2, now() + $3 * interval '1 second')
                 ON CONFLICT (user_id) DO UPDATE
                 SET digest = excluded.digest, expires_at = excluded.expires_at",
                &values,
            ),
        ];
        self.steps(QUERY_TIME, &steps).await.map(drop)
    }

    pub async fn password_link_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let sql = "SELECT u.* FROM password_links l JOIN users u ON u.id = l.user_id
                   WHERE l.digest = $1 AND l.expires_at > now() AND u.active";
        let rows = self.rows(sql, &[digest.into()]).await?;
        rows.first().map(user).transpose()
    }

    pub async fn use_password_link(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        // Deleting it is what decides who used it, if there are two at once.
        let sql = "DELETE FROM password_links l USING users u
                   WHERE u.id = l.user_id AND l.digest = $1 AND l.expires_at > now() AND u.active
                   RETURNING u.*";
        let rows = self.rows(sql, &[digest.into()]).await?;
        rows.first().map(user).transpose()
    }

    pub async fn create_session(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        let values = [digest.into(), user_id.into(), seconds(duration)];
        let steps: [Step; 2] = [
            ("DELETE FROM sessions WHERE expires_at <= now()", &[]),
            (
                "INSERT INTO sessions (digest, user_id, expires_at)
                 VALUES ($1, $2, now() + $3 * interval '1 second')",
                &values,
            ),
        ];
        self.steps(QUERY_TIME, &steps).await.map(drop)
    }

    pub async fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let sql = "SELECT u.* FROM sessions s JOIN users u ON u.id = s.user_id
                   WHERE s.digest = $1 AND s.expires_at > now() AND u.active";
        let rows = self.rows(sql, &[digest.into()]).await?;
        rows.first().map(user).transpose()
    }

    pub async fn count_other_sessions(&self, user: i32, this: &[u8]) -> Result<usize, WebError> {
        let sql = "SELECT COUNT(*) AS n FROM sessions
                   WHERE user_id = $1 AND digest <> $2 AND expires_at > now()";
        count(&self.rows(sql, &[user.into(), this.into()]).await?)
    }

    pub async fn delete_other_sessions(&self, user: i32, this: &[u8]) -> Result<(), WebError> {
        let sql = "DELETE FROM sessions WHERE user_id = $1 AND digest <> $2";
        self.rows(sql, &[user.into(), this.into()]).await.map(drop)
    }

    pub async fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        let sql = "DELETE FROM sessions WHERE digest = $1";
        self.rows(sql, &[digest.into()]).await.map(drop)
    }
}

/// Others can still read, but not save, until the end.
const LOCK_USERS: &str = "LOCK TABLE users IN SHARE ROW EXCLUSIVE MODE";
const LOCK_CUSTOMERS: &str = "LOCK TABLE customers IN SHARE ROW EXCLUSIVE MODE";

async fn run(client: &mut PgConnection, steps: &[Step<'_>]) -> sqlx::Result<Vec<PgRow>> {
    if let [step] = steps {
        return run_one(client, step).await;
    }
    // Without the `commit`, whatever stops it undoes everything.
    let mut transaction = client.begin().await?;
    let mut rows = Vec::new();
    for step in steps {
        rows = run_one(&mut transaction, step).await?;
    }
    transaction.commit().await?;
    Ok(rows)
}

async fn run_one(client: &mut PgConnection, (sql, values): &Step<'_>) -> sqlx::Result<Vec<PgRow>> {
    // Safe: they are written in this file and the next, and what people type goes in `values`.
    let mut query = sqlx::query(AssertSqlSafe(*sql));
    for value in *values {
        query = match *value {
            Value::Int(n) => query.bind(n),
            Value::Long(n) => query.bind(n),
            Value::Bool(yes) => query.bind(yes),
            // The only character that PostgreSQL can't keep.
            Value::Text(text) => query.bind(text.map(|text| text.replace('\0', "\u{fffd}"))),
            Value::Bytes(bytes) => query.bind(bytes.to_vec()),
            Value::Day(day) => query.bind(day),
            Value::Time(time) => query.bind(time),
            Value::Numbers(all) => query.bind(all.to_vec()),
            Value::Texts(all) => {
                let clean = all.iter().map(|text| text.replace('\0', "\u{fffd}"));
                query.bind(clean.collect::<Vec<_>>())
            }
        };
    }
    query.fetch_all(client).await
}

async fn create_database(settings: &Settings) -> sqlx::Result<()> {
    let mut client = PgConnection::connect_with(&settings.options("postgres")).await?;
    // The same everywhere, whatever the language of the server is.
    let sql = format!(
        "CREATE DATABASE {} TEMPLATE template0 ENCODING 'UTF8' LOCALE 'C'",
        quoted(&settings.database)
    );
    let result = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut client).await;
    client.close().await?;
    match result {
        // Another copy of the application got there first.
        Err(error) if code(&error).as_deref() == Some("42P04") => Ok(()),
        result => result.map(drop),
    }
}

/// Applies the pending migrations. The lock keeps two copies of the application from doing it
/// at the same time.
async fn migrate(pool: &PgPool, sample_data: bool) -> sqlx::Result<()> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(MIGRATIONS_LOCK)
        .execute(&mut *transaction)
        .await?;
    sqlx::raw_sql(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
             name       TEXT PRIMARY KEY,
             applied_at TIMESTAMPTZ NOT NULL DEFAULT now()
         )",
    )
    .execute(&mut *transaction)
    .await?;
    for (name, migration) in MIGRATIONS {
        if name == SAMPLE && !sample_data {
            continue;
        }
        let new = "INSERT INTO schema_migrations (name) VALUES ($1) ON CONFLICT DO NOTHING";
        let new = sqlx::query(new).bind(name).execute(&mut *transaction);
        if new.await?.rows_affected() == 1 {
            sqlx::raw_sql(migration).execute(&mut *transaction).await?;
        }
    }
    transaction.commit().await
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// PostgreSQL's code for an error, if it comes from there.
fn code(error: &sqlx::Error) -> Option<String> {
    Some(error.as_database_error()?.code()?.into_owned())
}

/// Whether PostgreSQL undid a query because it and another were waiting for each other.
/// The other one goes on, so this one can start over.
fn try_again(error: &sqlx::Error, attempt: u32) -> bool {
    let again = attempt < 3 && code(error).as_deref() == Some("40P01");
    if again {
        tracing::warn!("deadlock: trying again");
    }
    again
}

fn internal(error: impl ToString) -> WebError {
    WebError::Internal(error.to_string())
}

fn column<'r, T>(row: &'r PgRow, name: &str) -> Result<T, WebError>
where
    T: sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>,
{
    row.try_get(name).map_err(internal)
}

/// Such as `2026-12-22T15:04:05Z`.
fn time_of(row: &PgRow, name: &str) -> Result<String, WebError> {
    let time: DateTime<Utc> = column(row, name)?;
    Ok(time.format("%FT%TZ").to_string())
}

/// The `n` of the only row.
fn count(rows: &[PgRow]) -> Result<usize, WebError> {
    let count: i64 = column(rows.first().ok_or(WebError::NotFound)?, "n")?;
    Ok(count as usize)
}

/// How many to take for a page, and how many to skip.
fn page_of<'a>(current: usize) -> (Value<'a>, Value<'a>) {
    let skip = (current - 1) * PER_PAGE;
    (Value::Long(PER_PAGE as i64), Value::Long(skip as i64))
}

fn seconds<'a>(duration: Duration) -> Value<'a> {
    Value::Long(duration.as_secs() as i64)
}

fn user(row: &PgRow) -> Result<User, WebError> {
    let role: String = column(row, "role")?;
    Ok(User {
        id: column(row, "id")?,
        name: column(row, "name")?,
        email: column(row, "email")?,
        role: Role::from_name(&role).ok_or_else(|| internal(format!("unknown role {role}")))?,
        active: column(row, "active")?,
        emails: Emails {
            changes: column(row, "emails")?,
            new: column(row, "emails_new")?,
            due: column(row, "emails_due")?,
        },
        version: column(row, "version")?,
    })
}

fn customer(row: &PgRow) -> Result<Customer, WebError> {
    Ok(Customer {
        id: column(row, "id")?,
        name: column(row, "name")?,
        email: column(row, "email")?,
        active: column(row, "active")?,
        version: column(row, "version")?,
    })
}

impl From<i32> for Value<'_> {
    fn from(number: i32) -> Self {
        Self::Int(Some(number))
    }
}

impl From<Option<i32>> for Value<'_> {
    fn from(number: Option<i32>) -> Self {
        Self::Int(number)
    }
}

impl From<bool> for Value<'_> {
    fn from(yes: bool) -> Self {
        Self::Bool(yes)
    }
}

impl From<Option<NaiveDate>> for Value<'_> {
    fn from(day: Option<NaiveDate>) -> Self {
        Self::Day(day)
    }
}

impl<'a> From<&'a str> for Value<'a> {
    fn from(text: &'a str) -> Self {
        Self::Text(Some(text))
    }
}

impl<'a> From<&'a [u8]> for Value<'a> {
    fn from(bytes: &'a [u8]) -> Self {
        Self::Bytes(bytes)
    }
}

#[cfg(test)]
impl Store {
    /// Runs a query that never ends in time.
    pub async fn slow_query(&self) -> Result<(), WebError> {
        self.rows("SELECT pg_sleep(60)::text", &[]).await.map(drop)
    }

    /// Locks two users, one after the other. In opposite orders, they get stuck.
    pub async fn lock_in_order(&self, first: i32, second: i32) -> Result<(), WebError> {
        const LOCK: &str = "UPDATE users SET name = name WHERE id = $1";
        let steps: [Step; 3] = [
            (LOCK, &[first.into()]),
            ("SELECT pg_sleep(0.5)::text", &[]),
            (LOCK, &[second.into()]),
        ];
        self.steps(FILE_TIME, &steps).await.map(drop)
    }

    /// Closes every connection from the server, as when it restarts.
    pub async fn cut_connections(settings: &Settings) -> Result<(), String> {
        let sql = "SELECT pg_terminate_backend(pid) FROM pg_stat_activity
                   WHERE datname = $1 AND pid <> pg_backend_pid()";
        let mut client = PgConnection::connect_with(&settings.options("postgres"))
            .await
            .map_err(|e| e.to_string())?;
        let cut = sqlx::query(sql).bind(&settings.database);
        cut.execute(&mut client).await.map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Deletes the test database.
    pub async fn drop_database(settings: &Settings) -> Result<(), String> {
        assert!(settings.database.starts_with("zingy_test_"));
        let mut client = PgConnection::connect_with(&settings.options("postgres"))
            .await
            .map_err(|e| e.to_string())?;
        let sql = format!("DROP DATABASE {} WITH (FORCE)", quoted(&settings.database));
        let drop = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut client);
        drop.await.map_err(|e| e.to_string())?;
        Ok(())
    }
}
