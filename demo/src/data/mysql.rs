//! Data kept in MySQL, through `sqlx`.
//!
//! MariaDB isn't supported. It would need its own way to write `VALUES ROW(…)`, `AS new` in an
//! `INSERT`, `FOR SHARE`, `FOR UPDATE OF` and `max_execution_time`, and its own collations.

mod requests;

use super::common::{FILE_TIME, QUERY_TIME, customer_order, like_pattern};
use super::{
    Activity, ActivityFilter, Customer, CustomerOrder, Emails, PER_PAGE, Page, Role, Settings,
    User, UserSaved, bounds,
};
use chrono::{NaiveDate, NaiveDateTime};
use sqlx::{
    AssertSqlSafe, Connection, MySql, MySqlConnection, MySqlPool, Row,
    mysql::{
        MySqlConnectOptions, MySqlDatabaseError, MySqlPoolOptions, MySqlQueryResult, MySqlRow,
        MySqlSslMode,
    },
    pool::PoolConnection,
};
use std::{pin::Pin, time::Duration};
use zingy::{Migrations, WebError};

/// Applied in order, once each. Never edit one that has already run: add another. Each `CREATE`,
/// `ALTER` or `DROP` goes in its own.
const MIGRATIONS: &[(&str, &str)] = &[
    (
        "001_customers",
        include_str!("../../migrations/mysql/001_customers.sql"),
    ),
    (
        "002_users",
        include_str!("../../migrations/mysql/002_users.sql"),
    ),
    (
        "003_sessions",
        include_str!("../../migrations/mysql/003_sessions.sql"),
    ),
    (
        "004_password_links",
        include_str!("../../migrations/mysql/004_password_links.sql"),
    ),
    (
        "005_categories",
        include_str!("../../migrations/mysql/005_categories.sql"),
    ),
    (
        "006_requests",
        include_str!("../../migrations/mysql/006_requests.sql"),
    ),
    (
        "007_request_entries",
        include_str!("../../migrations/mysql/007_request_entries.sql"),
    ),
    (
        "008_attachments",
        include_str!("../../migrations/mysql/008_attachments.sql"),
    ),
    (
        "009_activity",
        include_str!("../../migrations/mysql/009_activity.sql"),
    ),
    (
        "010_turns",
        include_str!("../../migrations/mysql/010_turns.sql"),
    ),
    (
        "011_turns_rows",
        include_str!("../../migrations/mysql/011_turns_rows.sql"),
    ),
    (
        "012_setup_links",
        include_str!("../../migrations/mysql/012_setup_links.sql"),
    ),
];

/// It isn't a migration, because it is optional: `Migrations` doesn't let one come and go.
const SAMPLE: &str = include_str!("../../migrations/mysql/sample_customers.sql");

/// What the server has to accept at once: the largest file, of 10 MB, and what goes with it.
const LARGEST_PACKET: u64 = 12 * 1024 * 1024;

impl Settings {
    fn mysql(&self) -> MySqlConnectOptions {
        let (user, password) = self.login.as_ref().map_or(("", ""), |(u, p)| (u, p));
        MySqlConnectOptions::new()
            .host(&self.host)
            .port(self.port.unwrap_or(3306))
            .username(user)
            .password(password)
            // For what is compared with no column.
            .collation("utf8mb4_0900_as_ci")
            .ssl_mode(if self.is_here() {
                // The connection never leaves this computer.
                MySqlSslMode::Preferred
            } else if self.trust_cert {
                MySqlSslMode::Required
            } else {
                MySqlSslMode::VerifyIdentity
            })
    }
}

/// What a query is given.
#[derive(Clone, Copy)]
enum Value<'a> {
    Int(Option<i32>),
    Long(i64),
    Bool(bool),
    Text(&'a str),
    Bytes(&'a [u8]),
    Day(Option<NaiveDate>),
    Time(NaiveDateTime),
}

/// Something in progress in the database. Without the box, the ones of a whole request
/// would add up on the stack.
type Query<'a, T> = Pin<Box<dyn Future<Output = Result<T, WebError>> + Send + 'a>>;

#[derive(Clone)]
pub struct Store(MySqlPool);

impl Store {
    pub async fn connect(settings: &Settings) -> Result<Self, String> {
        check_server(settings).await?;
        let options = settings.mysql().database(&settings.database);
        let missing = match MySqlConnection::connect_with(&options).await {
            Ok(connection) => {
                let _ = connection.close().await;
                false
            }
            Err(error) if number(&error) == Some(1049) => true,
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
        let pool = MySqlPoolOptions::new()
            .max_connections(10)
            .acquire_timeout(Duration::from_secs(10))
            .after_connect(|connection, _| Box::pin(prepare(connection)))
            .connect_with(options)
            .await
            .map_err(|e| format!("can't connect: {e}"))?;
        let store = Self(pool);
        Migrations::new(MIGRATIONS)
            .run(&store.for_zingy())
            .await
            .map_err(|e| format!("can't update the tables: {e}"))?;
        if settings.sample_data {
            let added = store.add_sample().await;
            added.map_err(|e| format!("can't add the sample data: {e}"))?;
        }
        Ok(store)
    }

    /// Adds the sample customers, only the first time.
    async fn add_sample(&self) -> Result<(), WebError> {
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            client.lock(CUSTOMERS).await?;
            let sql = "INSERT INTO turns (name)
                       SELECT 'sample' WHERE NOT EXISTS (SELECT 1 FROM turns WHERE name = 'sample')";
            if client.execute(sql, &[]).await? == 1 {
                client.execute(SAMPLE, &[]).await?;
            }
            client.commit().await
        })
        .await
    }

    pub fn for_zingy(&self) -> zingy::Database {
        self.0.clone().into()
    }

    /// Does something with a connection, as many times as [`try_again`] says.
    fn within<'a, T, F>(
        &'a self,
        limit: Duration,
        work: impl Fn(Client) -> F + Send + 'a,
    ) -> Query<'a, T>
    where
        T: Send + 'a,
        F: Future<Output = sqlx::Result<T>> + Send + 'a,
    {
        Box::pin(async move {
            let mut attempt = 1;
            loop {
                let client =
                    Client::new(self.0.acquire().await.map_err(|e| {
                        WebError::Busy(format!("no connection to the database: {e}"))
                    })?);
                match tokio::time::timeout(limit, work(client)).await {
                    Ok(Err(error)) if try_again(&error, attempt) => attempt += 1,
                    Ok(result) => return result.map_err(failed),
                    Err(_) => return Err(WebError::Busy("the query took too long".into())),
                }
            }
        })
    }

    /// Runs one query and returns its rows.
    fn rows<'a>(&'a self, sql: &'a str, values: &'a [Value<'a>]) -> Query<'a, Vec<MySqlRow>> {
        self.rows_within(QUERY_TIME, sql, values)
    }

    fn rows_within<'a>(
        &'a self,
        limit: Duration,
        sql: &'a str,
        values: &'a [Value<'a>],
    ) -> Query<'a, Vec<MySqlRow>> {
        self.within(limit, move |mut client| async move {
            let result = client.rows(sql, values).await;
            client.release();
            result
        })
    }

    /// Runs one statement.
    fn run<'a>(&'a self, sql: &'a str, values: &'a [Value<'a>]) -> Query<'a, MySqlQueryResult> {
        self.within(QUERY_TIME, move |mut client| async move {
            let result = client.run(sql, values).await;
            client.release();
            result
        })
    }

    /// Runs one statement and returns how many rows it found. In an `UPDATE`, the ones that
    /// already were like that count too.
    async fn execute(&self, sql: &str, values: &[Value<'_>]) -> Result<u64, WebError> {
        Ok(self.run(sql, values).await?.rows_affected())
    }

    /// The same, and fails if it found none.
    async fn change(&self, sql: &str, values: &[Value<'_>]) -> Result<(), WebError> {
        match self.execute(sql, values).await? {
            0 => Err(WebError::NotFound),
            _ => Ok(()),
        }
    }

    /// Returns `None` if something else already has what can't be repeated.
    async fn change_unique(
        &self,
        sql: &str,
        values: &[Value<'_>],
    ) -> Result<Option<MySqlQueryResult>, WebError> {
        self.within(QUERY_TIME, |mut client| async move {
            let result = client.run(sql, values).await;
            client.release();
            unless_taken(result)
        })
        .await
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
        let pattern = Value::from(pattern.as_str());
        let sql = "SELECT COUNT(*) AS n FROM customers WHERE name LIKE ? OR email LIKE ?";
        let count = count(&self.rows(sql, &[pattern, pattern]).await?)?;
        let (current, total) = bounds(count, page);
        let sql = format!(
            "SELECT id, name, email, active, version FROM customers
             WHERE name LIKE ? OR email LIKE ?
             ORDER BY {} LIMIT ? OFFSET ?",
            customer_order(order)
        );
        let (take, skip) = page_of(current);
        let rows = self.rows(&sql, &[pattern, pattern, take, skip]).await?;
        Ok(Page {
            rows: rows.iter().map(customer).collect::<Result<_, _>>()?,
            current,
            total,
        })
    }

    pub async fn record_activity(&self, user_id: i32, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO activity (user_id, text) VALUES (?, ?)";
        self.change(sql, &[user_id.into(), text.into()]).await
    }

    pub async fn list_activity(
        &self,
        filter: &ActivityFilter,
        page: usize,
    ) -> Result<Page<Activity>, WebError> {
        let pattern = like_pattern(&filter.text);
        let mut from = String::from(
            "FROM activity a JOIN users u ON u.id = a.user_id
             WHERE (a.text LIKE ? OR u.name LIKE ?)",
        );
        let mut values: Vec<Value> = vec![pattern.as_str().into(), pattern.as_str().into()];
        if let Some(since) = filter.since {
            from += " AND a.created_at >= ?";
            values.push(Value::Time(since));
        }
        if let Some(until) = filter.until {
            from += " AND a.created_at < ?";
            values.push(Value::Time(until));
        }
        let sql = format!("SELECT COUNT(*) AS n {from}");
        let count = count(&self.rows(&sql, &values).await?)?;
        let (current, total) = bounds(count, page);
        let sql = format!(
            "SELECT u.name AS author, a.text, a.created_at
             {from} ORDER BY a.id DESC LIMIT ? OFFSET ?"
        );
        let (take, skip) = page_of(current);
        values.extend([take, skip]);
        let activity = |row| {
            Ok(Activity {
                author: column(row, "author")?,
                text: column(row, "text")?,
                created_at: time_of(row, "created_at")?,
            })
        };
        let rows = self.rows(&sql, &values).await?;
        Ok(Page {
            rows: rows.iter().map(activity).collect::<Result<_, WebError>>()?,
            current,
            total,
        })
    }

    pub async fn get(&self, id: i32) -> Result<Customer, WebError> {
        let sql = "SELECT id, name, email, active, version FROM customers WHERE id = ?";
        let rows = self.rows(sql, &[id.into()]).await?;
        customer(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create(&self, name: &str, email: &str, active: bool) -> Result<(), WebError> {
        let sql = "INSERT INTO customers (name, email, active) VALUES (?, ?, ?)";
        self.change(sql, &[name.into(), email.into(), active.into()])
            .await
    }

    pub async fn update(&self, c: Customer) -> Result<bool, WebError> {
        let sql = "UPDATE customers SET name = ?, email = ?, active = ?, version = version + 1
                   WHERE id = ? AND version = ?";
        let (name, email) = (c.name.as_str().into(), c.email.as_str().into());
        let values = [name, email, c.active.into(), c.id.into(), c.version.into()];
        Ok(self.execute(sql, &values).await? > 0)
    }

    pub async fn delete(&self, id: i32) -> Result<(), WebError> {
        let sql = "DELETE FROM customers WHERE id = ?";
        self.change(sql, &[id.into()]).await
    }

    pub async fn import(&self, all: &[(String, String)]) -> Result<usize, WebError> {
        if all.is_empty() {
            return Ok(0);
        }
        let sql = format!(
            "INSERT INTO customers (name, email, active)
             SELECT v.name, v.email, TRUE FROM (VALUES {}) AS v (name, email)
             WHERE NOT EXISTS (SELECT 1 FROM customers c
                               WHERE c.email_key = LOWER(v.email) COLLATE utf8mb4_0900_bin)",
            places("ROW(?, ?)", all.len())
        );
        let values: Vec<Value> = all
            .iter()
            .flat_map(|(name, email)| [name.as_str().into(), email.as_str().into()])
            .collect();
        let (sql, values) = (&sql, &values);
        // The lock keeps two people from importing the same ones at once.
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            client.lock(CUSTOMERS).await?;
            let added = client.execute(sql, values).await?;
            client.commit().await?;
            Ok(added as usize)
        })
        .await
    }

    pub async fn delete_several(&self, ids: &[i32]) -> Result<Vec<String>, WebError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let which = format!("FROM customers WHERE id IN ({})", places("?", ids.len()));
        let names = format!("SELECT name {which} ORDER BY id FOR UPDATE");
        let delete = format!("DELETE {which}");
        let values: Vec<Value> = ids.iter().map(|id| (*id).into()).collect();
        let (names, delete, values) = (&names, &delete, &values);
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            let rows = client.rows(names, values).await?;
            client.execute(delete, values).await?;
            client.commit().await?;
            rows.iter().map(|row| row.try_get("name")).collect()
        })
        .await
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
        let old = "DELETE FROM setup_links WHERE expires_at <= UTC_TIMESTAMP(6)";
        self.execute(old, &[]).await?;
        let sql = "INSERT INTO setup_links (digest, expires_at)
                   VALUES (?, UTC_TIMESTAMP(6) + INTERVAL ? SECOND)";
        let values = [digest.into(), seconds(duration)];
        self.execute(sql, &values).await.map(drop)
    }

    pub async fn is_setup_link(&self, digest: &[u8]) -> Result<bool, WebError> {
        let sql = "SELECT 1 FROM setup_links WHERE digest = ? AND expires_at > UTC_TIMESTAMP(6)";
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
                   SELECT ?, ?, ?, 'admin' WHERE NOT EXISTS (SELECT 1 FROM users)";
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            client.lock(USERS).await?;
            let values = [name.into(), email.into(), hash.into()];
            let created = client.execute(sql, &values).await?;
            client.commit().await?;
            Ok(created > 0)
        })
        .await
    }

    pub async fn create_user(
        &self,
        name: &str,
        email: &str,
        role: Role,
    ) -> Result<Option<i32>, WebError> {
        let sql = "INSERT INTO users (name, email, password_hash, role) VALUES (?, ?, '', ?)";
        let values = [name.into(), email.into(), role.name().into()];
        let created = self.change_unique(sql, &values).await?;
        created.as_ref().map(new_id).transpose()
    }

    pub async fn list_users(&self) -> Result<Vec<User>, WebError> {
        let sql = "SELECT * FROM users ORDER BY name, id";
        self.rows(sql, &[]).await?.iter().map(user).collect()
    }

    pub async fn get_user(&self, id: i32) -> Result<User, WebError> {
        let sql = "SELECT * FROM users WHERE id = ?";
        let rows = self.rows(sql, &[id.into()]).await?;
        user(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn update_user(&self, user: &User) -> Result<UserSaved, WebError> {
        // The lock keeps two administrators from removing each other at once.
        let found = "SELECT version,
                            EXISTS (SELECT 1 FROM users
                                    WHERE id <> ? AND email_key = LOWER(?)) AS taken,
                            EXISTS (SELECT 1 FROM users
                                    WHERE id <> ? AND role = 'admin' AND active) AS other_admins
                     FROM users WHERE id = ?";
        let save = "UPDATE users SET name = ?, email = ?, role = ?, active = ?,
                                     version = version + 1
                    WHERE id = ?";
        let (id, email) = (user.id.into(), user.email.as_str().into());
        let is_admin = user.role == Role::Admin && user.active;
        let saved = self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            client.lock(USERS).await?;
            let rows = client.rows(found, &[id, email, id, id]).await?;
            let Some(row) = rows.first() else {
                client.commit().await?;
                return Ok(None);
            };
            let result = if row.try_get::<i32, _>("version")? != user.version {
                UserSaved::Outdated
            } else if row.try_get("taken")? {
                UserSaved::EmailTaken
            } else if !is_admin && !row.try_get::<bool, _>("other_admins")? {
                UserSaved::LastAdmin
            } else {
                let (name, role) = (user.name.as_str().into(), user.role.name().into());
                let values = [name, email, role, user.active.into(), id];
                // Someone can be creating another one with that email right now.
                if unless_taken(client.run(save, &values).await)?.is_none() {
                    return Ok(Some(UserSaved::EmailTaken));
                }
                if !user.active {
                    let sessions = "DELETE FROM sessions WHERE user_id = ?";
                    client.execute(sessions, &[id]).await?;
                    let links = "DELETE FROM password_links WHERE user_id = ?";
                    client.execute(links, &[id]).await?;
                }
                UserSaved::Yes
            };
            client.commit().await?;
            Ok(Some(result))
        });
        saved.await?.ok_or(WebError::NotFound)
    }

    pub async fn set_emails(&self, user_id: i32, emails: Emails) -> Result<(), WebError> {
        let sql = "UPDATE users SET emails = ?, emails_new = ?, emails_due = ? WHERE id = ?";
        let Emails { changes, new, due } = emails;
        self.change(
            sql,
            &[changes.into(), new.into(), due.into(), user_id.into()],
        )
        .await
    }

    pub async fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        let sql = "SELECT * FROM users WHERE email_key = LOWER(?)";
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
        self.within(QUERY_TIME, |mut client| async move {
            client.begin().await?;
            let password = "UPDATE users SET password_hash = ? WHERE id = ?";
            client.execute(password, &[hash.into(), id]).await?;
            let sessions = "DELETE FROM sessions WHERE user_id = ? AND digest <> ?";
            client.execute(sessions, &[id, keep.into()]).await?;
            let links = "DELETE FROM password_links WHERE user_id = ?";
            client.execute(links, &[id]).await?;
            client.commit().await
        })
        .await
    }

    pub async fn create_password_link(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        let old = "DELETE FROM password_links WHERE expires_at <= UTC_TIMESTAMP(6)";
        self.execute(old, &[]).await?;
        let sql = "INSERT INTO password_links (digest, user_id, expires_at)
                   VALUES (?, ?, UTC_TIMESTAMP(6) + INTERVAL ? SECOND) AS new
                   ON DUPLICATE KEY UPDATE digest = new.digest, expires_at = new.expires_at";
        let values = [digest.into(), user_id.into(), seconds(duration)];
        self.execute(sql, &values).await.map(drop)
    }

    pub async fn password_link_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let sql = "SELECT u.* FROM password_links l JOIN users u ON u.id = l.user_id
                   WHERE l.digest = ? AND l.expires_at > UTC_TIMESTAMP(6) AND u.active";
        let rows = self.rows(sql, &[digest.into()]).await?;
        rows.first().map(user).transpose()
    }

    pub async fn use_password_link(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let user = self.password_link_user(digest).await?;
        // Deleting it is what decides who used it, if there are two at once.
        let sql = "DELETE FROM password_links WHERE digest = ?";
        let used = self.execute(sql, &[digest.into()]).await? > 0;
        Ok(user.filter(|_| used))
    }

    pub async fn create_session(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        let old = "DELETE FROM sessions WHERE expires_at <= UTC_TIMESTAMP(6)";
        self.execute(old, &[]).await?;
        let sql = "INSERT INTO sessions (digest, user_id, expires_at)
                   VALUES (?, ?, UTC_TIMESTAMP(6) + INTERVAL ? SECOND)";
        let values = [digest.into(), user_id.into(), seconds(duration)];
        self.execute(sql, &values).await.map(drop)
    }

    pub async fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let sql = "SELECT u.* FROM sessions s JOIN users u ON u.id = s.user_id
                   WHERE s.digest = ? AND s.expires_at > UTC_TIMESTAMP(6) AND u.active";
        let rows = self.rows(sql, &[digest.into()]).await?;
        rows.first().map(user).transpose()
    }

    pub async fn count_other_sessions(&self, user: i32, this: &[u8]) -> Result<usize, WebError> {
        let sql = "SELECT COUNT(*) AS n FROM sessions
                   WHERE user_id = ? AND digest <> ? AND expires_at > UTC_TIMESTAMP(6)";
        count(&self.rows(sql, &[user.into(), this.into()]).await?)
    }

    pub async fn delete_other_sessions(&self, user: i32, this: &[u8]) -> Result<(), WebError> {
        let sql = "DELETE FROM sessions WHERE user_id = ? AND digest <> ?";
        self.execute(sql, &[user.into(), this.into()])
            .await
            .map(drop)
    }

    pub async fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        let sql = "DELETE FROM sessions WHERE digest = ?";
        self.execute(sql, &[digest.into()]).await.map(drop)
    }
}

/// Rows of `turns`, for [`Client::lock`].
const USERS: &str = "users";
const CUSTOMERS: &str = "customers";

/// A connection. Until it is `done` it doesn't go back to the pool: if something fails or nobody
/// waits any more, it is closed, and MySQL undoes what wasn't saved.
struct Client {
    pooled: PoolConnection<MySql>,
    done: bool,
}

impl Drop for Client {
    fn drop(&mut self) {
        if !self.done {
            self.pooled.close_on_drop();
        }
    }
}

impl Client {
    fn new(pooled: PoolConnection<MySql>) -> Self {
        Self {
            pooled,
            done: false,
        }
    }

    /// From here until [`Self::commit`], all or nothing.
    async fn begin(&mut self) -> sqlx::Result<()> {
        self.command("START TRANSACTION").await
    }

    async fn commit(mut self) -> sqlx::Result<()> {
        self.command("COMMIT").await?;
        self.release();
        Ok(())
    }

    /// Gives it back. Not in the middle of a transaction.
    fn release(mut self) {
        self.done = true;
    }

    async fn command(&mut self, sql: &'static str) -> sqlx::Result<()> {
        sqlx::raw_sql(sql)
            .execute(&mut *self.pooled)
            .await
            .map(drop)
    }

    /// Waits for whoever has it, until the end of their transaction.
    async fn lock(&mut self, turn: &str) -> sqlx::Result<()> {
        let sql = "SELECT name FROM turns WHERE name = ? FOR UPDATE";
        let found = self.rows(sql, &[turn.into()]).await?;
        // Without it, nobody would wait for anybody.
        found.first().map(drop).ok_or(sqlx::Error::RowNotFound)
    }

    async fn rows(&mut self, sql: &str, values: &[Value<'_>]) -> sqlx::Result<Vec<MySqlRow>> {
        query(sql, values).fetch_all(&mut *self.pooled).await
    }

    async fn run(&mut self, sql: &str, values: &[Value<'_>]) -> sqlx::Result<MySqlQueryResult> {
        query(sql, values).execute(&mut *self.pooled).await
    }

    async fn execute(&mut self, sql: &str, values: &[Value<'_>]) -> sqlx::Result<u64> {
        Ok(self.run(sql, values).await?.rows_affected())
    }
}

fn query<'q>(
    sql: &str,
    values: &[Value<'q>],
) -> sqlx::query::Query<'q, MySql, sqlx::mysql::MySqlArguments> {
    // Safe: they are written in this file and the next, and what people type goes in `values`.
    let query = sqlx::query(AssertSqlSafe(sql));
    values.iter().fold(query, |query, value| match *value {
        Value::Int(n) => query.bind(n),
        Value::Long(n) => query.bind(n),
        Value::Bool(yes) => query.bind(yes),
        Value::Text(text) => query.bind(text),
        Value::Bytes(bytes) => query.bind(bytes),
        Value::Day(day) => query.bind(day),
        Value::Time(time) => query.bind(time),
    })
}

/// The same place for a value, so many times.
fn places(one: &str, count: usize) -> String {
    vec![one; count].join(", ")
}

async fn create_database(settings: &Settings) -> sqlx::Result<()> {
    let mut client = MySqlConnection::connect_with(&settings.mysql()).await?;
    let sql = format!(
        "CREATE DATABASE IF NOT EXISTS {}
         CHARACTER SET utf8mb4 COLLATE utf8mb4_0900_as_ci",
        quoted(&settings.database)
    );
    let result = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut client).await;
    client.close().await?;
    result.map(drop)
}

/// Leaves a new connection as the queries here expect it, whatever the server is set to.
async fn prepare(client: &mut MySqlConnection) -> sqlx::Result<()> {
    // Strict, so that what doesn't fit is an error and isn't cut. Each query sees what others
    // saved before it, as in the other databases, and doesn't lock what isn't there yet.
    // The limits are for what nobody waits for any more.
    let sql = format!(
        "SET SESSION sql_mode = 'TRADITIONAL,ONLY_FULL_GROUP_BY',
             SESSION transaction_isolation = 'READ-COMMITTED',
             SESSION innodb_lock_wait_timeout = {},
             SESSION max_execution_time = {}",
        QUERY_TIME.as_secs(),
        FILE_TIME.as_millis()
    );
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(client)
        .await
        .map(drop)
}

/// Better now than when someone adds a file: MySQL would only close the connection.
async fn check_server(settings: &Settings) -> Result<(), String> {
    let error = |e: sqlx::Error| format!("can't connect: {e}");
    let mut client = MySqlConnection::connect_with(&settings.mysql())
        .await
        .map_err(error)?;
    let (version, packet): (String, u64) = sqlx::query_as("SELECT VERSION(), @@max_allowed_packet")
        .fetch_one(&mut client)
        .await
        .map_err(error)?;
    let _ = client.close().await;
    check_settings(&version, packet)
}

fn check_settings(version: &str, packet: u64) -> Result<(), String> {
    if version.contains("MariaDB") {
        return Err(format!("this needs MySQL, and the server is {version}"));
    }
    if packet < LARGEST_PACKET {
        return Err(format!(
            "files of 10 MB don't fit in the server: its max_allowed_packet is {packet}, and it \
             needs {LARGEST_PACKET} or more"
        ));
    }
    Ok(())
}

fn quoted(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// MySQL's number for an error, if it comes from there.
fn number(error: &sqlx::Error) -> Option<u16> {
    let error = error.as_database_error()?;
    Some(error.try_downcast_ref::<MySqlDatabaseError>()?.number())
}

/// Whether MySQL undid a transaction because it and another were waiting for each other.
/// The other one goes on, so this one can start over.
fn try_again(error: &sqlx::Error, attempt: u32) -> bool {
    let again = attempt < 3 && number(error) == Some(1213);
    if again {
        tracing::warn!("deadlock: trying again");
    }
    again
}

/// Turns the error of what can't be repeated into `None`.
fn unless_taken<T>(result: sqlx::Result<T>) -> sqlx::Result<Option<T>> {
    match result {
        Err(error) if number(&error) == Some(1062) => Ok(None),
        result => result.map(Some),
    }
}

fn failed(error: sqlx::Error) -> WebError {
    match number(&error) {
        // Someone else had it locked, or the server gave up on it.
        Some(1205 | 3024) => WebError::Busy(error.to_string()),
        _ => internal(error),
    }
}

fn internal(error: impl ToString) -> WebError {
    WebError::Internal(error.to_string())
}

fn column<'r, T>(row: &'r MySqlRow, name: &str) -> Result<T, WebError>
where
    T: sqlx::Decode<'r, MySql> + sqlx::Type<MySql>,
{
    row.try_get(name).map_err(internal)
}

/// The number of the row just created.
fn new_id(result: &MySqlQueryResult) -> Result<i32, WebError> {
    result.last_insert_id().try_into().map_err(internal)
}

/// Such as `2026-12-22T15:04:05Z`.
fn time_of(row: &MySqlRow, name: &str) -> Result<String, WebError> {
    let time: NaiveDateTime = column(row, name)?;
    Ok(time.format("%FT%TZ").to_string())
}

/// The `n` of the only row.
fn count(rows: &[MySqlRow]) -> Result<usize, WebError> {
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

fn user(row: &MySqlRow) -> Result<User, WebError> {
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

fn customer(row: &MySqlRow) -> Result<Customer, WebError> {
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
        Self::Text(text)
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
        self.rows("SELECT SLEEP(60)", &[]).await.map(drop)
    }

    /// Locks two users, one after the other. In opposite orders, they get stuck.
    pub async fn lock_in_order(&self, first: i32, second: i32) -> Result<(), WebError> {
        const LOCK: &str = "UPDATE users SET name = name WHERE id = ?";
        self.within(FILE_TIME, |mut client| async move {
            client.begin().await?;
            client.execute(LOCK, &[first.into()]).await?;
            client.rows("SELECT SLEEP(0.5)", &[]).await?;
            client.execute(LOCK, &[second.into()]).await?;
            client.commit().await
        })
        .await
    }

    /// Closes every connection from the server, as when it restarts.
    pub async fn cut_connections(settings: &Settings) -> Result<(), String> {
        let sql = "SELECT id FROM performance_schema.processlist WHERE db = ?";
        let mut client = MySqlConnection::connect_with(&settings.mysql())
            .await
            .map_err(|e| e.to_string())?;
        let all = sqlx::query_scalar::<_, u64>(sql).bind(&settings.database);
        for id in all
            .fetch_all(&mut client)
            .await
            .map_err(|e| e.to_string())?
        {
            let kill = sqlx::raw_sql(AssertSqlSafe(format!("KILL {id}")));
            // 1094: it closed on its own in the meantime.
            if let Err(error) = kill.execute(&mut client).await
                && number(&error) != Some(1094)
            {
                return Err(error.to_string());
            }
        }
        Ok(())
    }

    /// Deletes the test database.
    pub async fn drop_database(settings: &Settings) -> Result<(), String> {
        assert!(settings.database.starts_with("zingy_test_"));
        let mut client = MySqlConnection::connect_with(&settings.mysql())
            .await
            .map_err(|e| e.to_string())?;
        let sql = format!("DROP DATABASE {}", quoted(&settings.database));
        let drop = sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut client);
        drop.await.map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_servers_that_would_fail_later() {
        assert!(check_settings("8.4.7", 64 << 20).is_ok());
        let small = check_settings("8.4.7", 4 << 20).unwrap_err();
        assert!(small.contains("max_allowed_packet"));
        let other = check_settings("11.8.10-MariaDB-ubu2404", 64 << 20).unwrap_err();
        assert!(other.contains("needs MySQL"));
    }
}
