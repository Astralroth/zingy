//! Data kept in SQL Server, through Microsoft's `mssql-rs` driver.

mod requests;

use super::{
    Activity, ActivityFilter, Customer, CustomerColumn, CustomerOrder, Emails, PER_PAGE, Page,
    Role, User, UserSaved, bounds,
};
use chrono::NaiveDateTime;
use mssql_rs::{
    AuthMethod, Client, Config, EncryptionLevel, Pool, PooledConnection, Row, TdsManager, ToSql,
};
use std::{pin::Pin, process::Command, time::Duration};
use zingy::WebError;

/// Applied in order, once each. Never edit one that has already run: add another.
const MIGRATIONS: [(&str, &str); 12] = [
    (
        "001_customers",
        include_str!("../../migrations/001_customers.sql"),
    ),
    (
        "002_sample_customers",
        include_str!("../../migrations/002_sample_customers.sql"),
    ),
    ("003_users", include_str!("../../migrations/003_users.sql")),
    (
        "004_roles_and_password_links",
        include_str!("../../migrations/004_roles_and_password_links.sql"),
    ),
    (
        "005_customer_version",
        include_str!("../../migrations/005_customer_version.sql"),
    ),
    (
        "006_requests",
        include_str!("../../migrations/006_requests.sql"),
    ),
    (
        "007_request_planning",
        include_str!("../../migrations/007_request_planning.sql"),
    ),
    (
        "008_attachments",
        include_str!("../../migrations/008_attachments.sql"),
    ),
    (
        "009_reminders",
        include_str!("../../migrations/009_reminders.sql"),
    ),
    (
        "010_user_version",
        include_str!("../../migrations/010_user_version.sql"),
    ),
    (
        "011_activity",
        include_str!("../../migrations/011_activity.sql"),
    ),
    (
        "012_email_choices",
        include_str!("../../migrations/012_email_choices.sql"),
    ),
];

/// The only optional one.
const SAMPLE: &str = "002_sample_customers";

/// How long a query can take. The driver has no limit of its own.
const QUERY_TIME: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });

/// The same for the ones that send or receive a file.
const FILE_TIME: Duration = Duration::from_secs(120);

const LOCALDB: &str = "(localdb)\\";

/// Where the database is and how to sign in.
pub struct Settings {
    /// `server`, `server\Instance`, `.\Instance` for this computer without using
    /// the network, or `(localdb)\Instance`.
    pub host: String,
    pub port: Option<u16>,
    pub database: String,
    /// User and password. Without them, the Windows account is used.
    pub login: Option<(String, String)>,
    /// Accepts a certificate that can't be verified. Only for development.
    pub trust_cert: bool,
    /// Adds made-up customers to a new database.
    pub sample_data: bool,
}

impl Settings {
    /// Reads the `DB_*` variables. Returns `None` when `DB_HOST` is not set.
    pub fn from_env() -> Result<Option<Self>, String> {
        let var = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
        let Some(host) = var("DB_HOST") else {
            return Ok(None);
        };
        let login = match (var("DB_USER"), var("DB_PASSWORD")) {
            (Some(user), Some(password)) => Some((user, password)),
            (None, None) => None,
            _ => return Err("set both DB_USER and DB_PASSWORD, or neither".into()),
        };
        let port = var("DB_PORT").map(|p| p.parse()).transpose();
        Ok(Some(Self {
            host,
            port: port.map_err(|_| "DB_PORT is not a valid port")?,
            database: var("DB_NAME").unwrap_or_else(|| "zingy_demo".into()),
            login,
            trust_cert: var("DB_TRUST_CERT").is_some_and(|v| v == "true"),
            sample_data: var("SAMPLE_DATA").is_some_and(|v| v == "true"),
        }))
    }

    /// Server and instance names.
    fn server(&self) -> (&str, Option<&str>) {
        match self.host.split_once('\\') {
            Some((server, instance)) => (server, Some(instance)),
            None => (&self.host, None),
        }
    }

    /// Whether the server is on this computer and is reached without the network.
    /// A port asks for the network, as when SQL Server runs in a container.
    fn is_local(&self) -> bool {
        let (server, instance) = self.server();
        let this_computer = || {
            let name = std::env::var("COMPUTERNAME").unwrap_or_default();
            ["localhost", &name]
                .iter()
                .any(|n| server.eq_ignore_ascii_case(n))
        };
        server == "(localdb)"
            || self.port.is_none() && (server == "." || instance.is_some() && this_computer())
    }

    fn config(&self, database: &str) -> Result<Config, String> {
        let mut config = Config::new();
        config.database(database).application_name("zingy-demo");
        config.authentication(match &self.login {
            Some((user, password)) => AuthMethod::sql_server(user, password),
            None => AuthMethod::integrated(),
        });
        if self.is_local() {
            // The connection never leaves this computer.
            config.encryption(EncryptionLevel::Off).trust_cert();
        } else {
            config.encryption(EncryptionLevel::Required);
            if self.trust_cert {
                config.trust_cert();
            }
        }
        if let Some(instance) = self.host.strip_prefix(LOCALDB) {
            config.named_pipe(Some(localdb_pipe(instance)?));
            return Ok(config);
        }
        let (server, instance) = self.server();
        if self.is_local() {
            config.host(".").shared_memory();
        } else {
            config.host(server).port(self.port.unwrap_or(1433));
        }
        // With a port, the instance name is not needed to find the server.
        if let (Some(instance), None) = (instance, self.port) {
            config.instance_name(instance);
        }
        Ok(config)
    }
}

/// Starts a LocalDB instance and returns its pipe, which changes every time.
fn localdb_pipe(instance: &str) -> Result<String, String> {
    let run = |action| {
        Command::new("sqllocaldb")
            .args([action, instance])
            .output()
            .map_err(|e| format!("can't run sqllocaldb: {e}"))
    };
    run("start")?;
    let info = run("info")?.stdout;
    String::from_utf8_lossy(&info)
        .split_whitespace()
        .find_map(|word| word.strip_prefix("np:"))
        .map(str::to_owned)
        .ok_or_else(|| format!("LocalDB instance {instance} did not start"))
}

/// A query in progress. The driver's take a lot of memory: without the box, the ones
/// of a whole request would add up on the stack and overflow it.
type Query<'a, T> = Pin<Box<dyn Future<Output = Result<T, WebError>> + Send + 'a>>;

#[derive(Clone)]
pub struct Store(Pool);

impl Store {
    pub async fn connect(settings: &Settings) -> Result<Self, String> {
        // On a real server the database is created by whoever manages it.
        if settings.is_local() || cfg!(test) {
            create_database(settings)
                .await
                .map_err(|e| format!("can't create the database: {e}"))?;
        }
        let pool = Pool::builder(TdsManager::new(settings.config(&settings.database)?))
            .max_size(10)
            .runtime(deadpool::Runtime::Tokio1)
            .wait_timeout(Some(Duration::from_secs(10)))
            .create_timeout(Some(Duration::from_secs(15)))
            // Connections are checked before reusing them.
            .recycle_timeout(Some(Duration::from_secs(5)))
            .build()
            .map_err(|e| e.to_string())?;
        let mut client = pool
            .get()
            .await
            .map_err(|e| format!("can't connect: {e}"))?;
        migrate(&mut client, settings.sample_data)
            .await
            .map_err(|e| format!("can't update the tables: {e}"))?;
        drop(client);
        Ok(Self(pool))
    }

    async fn client(&self) -> Result<PooledConnection, WebError> {
        let busy = |error| WebError::Busy(format!("no connection to the database: {error}"));
        self.0.get().await.map_err(busy)
    }

    /// Runs a query and returns its rows. It can run more than once, as [`try_again`]
    /// says: if it changes several things, they must go in a transaction.
    fn rows<'a>(&'a self, sql: &'a str, params: &'a [&'a dyn ToSql]) -> Query<'a, Vec<Row>> {
        self.rows_within(QUERY_TIME, sql, params)
    }

    fn rows_within<'a>(
        &'a self,
        limit: Duration,
        sql: &'a str,
        params: &'a [&'a dyn ToSql],
    ) -> Query<'a, Vec<Row>> {
        Box::pin(async move {
            let mut attempt = 1;
            loop {
                let mut client = self.client().await?;
                match in_time(limit, client.query(sql, params)).await {
                    Err(error) if try_again(&error, attempt) => attempt += 1,
                    result => return Ok(result?.into_first_result()),
                }
            }
        })
    }

    /// Runs a statement on one row and fails if it doesn't exist.
    async fn change(&self, sql: &str, params: &[&dyn ToSql]) -> Result<(), WebError> {
        if self.execute(sql, params).await? == 0 {
            Err(WebError::NotFound)
        } else {
            Ok(())
        }
    }

    pub async fn ping(&self) -> Result<(), WebError> {
        self.rows("SELECT 1 AS n", &[]).await.map(drop)
    }

    pub async fn search(
        &self,
        text: &str,
        order: CustomerOrder,
        page: usize,
    ) -> Result<Page<Customer>, WebError> {
        let pattern = like_pattern(text);
        let count = self
            .rows(
                r"SELECT COUNT_BIG(*) AS n FROM customers
                  WHERE name LIKE @P1 ESCAPE '\' OR email LIKE @P1 ESCAPE '\'",
                &[&pattern],
            )
            .await?;
        let count: i64 = column(count.first().ok_or(WebError::NotFound)?, "n")?;
        let (current, total) = bounds(count as usize, page);
        // Always up to the number: without it, two pages could repeat someone.
        let order = match (order.by, order.reverse) {
            (CustomerColumn::Name, false) => "name, id",
            (CustomerColumn::Name, true) => "name DESC, id DESC",
            (CustomerColumn::Email, false) => "email, name, id",
            (CustomerColumn::Email, true) => "email DESC, name DESC, id DESC",
            (CustomerColumn::Status, false) => "active DESC, name, id",
            (CustomerColumn::Status, true) => "active, name DESC, id DESC",
        };
        let sql = format!(
            r"SELECT id, name, email, active, version FROM customers
              WHERE name LIKE @P1 ESCAPE '\' OR email LIKE @P1 ESCAPE '\'
              ORDER BY {order}
              OFFSET @P2 ROWS FETCH NEXT @P3 ROWS ONLY"
        );
        let rows = self
            .rows(
                &sql,
                &[
                    &pattern,
                    &(((current - 1) * PER_PAGE) as i64),
                    &(PER_PAGE as i64),
                ],
            )
            .await?;
        let rows = rows.iter().map(customer).collect::<Result<_, _>>()?;
        Ok(Page {
            rows,
            current,
            total,
        })
    }

    pub async fn record_activity(&self, user_id: i32, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO activity (user_id, text) VALUES (@P1, @P2)";
        self.change(sql, &[&user_id, &text]).await
    }

    pub async fn list_activity(
        &self,
        filter: &ActivityFilter,
        page: usize,
    ) -> Result<Page<Activity>, WebError> {
        const FROM: &str = r"FROM activity a JOIN users u ON u.id = a.user_id
            WHERE (a.text LIKE @P1 ESCAPE '\' OR u.name LIKE @P1 ESCAPE '\')
              AND (@P2 = '' OR a.created_at >= CONVERT(DATETIME2, NULLIF(@P2, ''), 126))
              AND (@P3 = '' OR a.created_at < CONVERT(DATETIME2, NULLIF(@P3, ''), 126))";
        let time = |time: Option<NaiveDateTime>| {
            time.map_or(String::new(), |time| time.format("%FT%T").to_string())
        };
        let pattern = like_pattern(&filter.text);
        let (since, until) = (time(filter.since), time(filter.until));
        let sql = format!("SELECT COUNT_BIG(*) AS n {FROM}");
        let count = self.rows(&sql, &[&pattern, &since, &until]).await?;
        let count: i64 = column(count.first().ok_or(WebError::NotFound)?, "n")?;
        let (current, total) = bounds(count as usize, page);
        let sql = format!(
            "SELECT u.name AS author, a.text,
                    CONVERT(NVARCHAR(19), a.created_at, 126) + 'Z' AS created_at
             {FROM} ORDER BY a.id DESC OFFSET @P4 ROWS FETCH NEXT @P5 ROWS ONLY"
        );
        let skipped = ((current - 1) * PER_PAGE) as i64;
        let take = PER_PAGE as i64;
        let params: [&dyn ToSql; 5] = [&pattern, &since, &until, &skipped, &take];
        let activity = |row| {
            Ok(Activity {
                author: column(row, "author")?,
                text: column(row, "text")?,
                created_at: column(row, "created_at")?,
            })
        };
        let rows = self.rows(&sql, &params).await?;
        Ok(Page {
            rows: rows.iter().map(activity).collect::<Result<_, WebError>>()?,
            current,
            total,
        })
    }

    pub async fn get(&self, id: i32) -> Result<Customer, WebError> {
        let sql = "SELECT id, name, email, active, version FROM customers WHERE id = @P1";
        let rows = self.rows(sql, &[&id]).await?;
        customer(rows.first().ok_or(WebError::NotFound)?)
    }

    pub async fn create(&self, name: &str, email: &str, active: bool) -> Result<(), WebError> {
        let sql = "INSERT INTO customers (name, email, active) VALUES (@P1, @P2, @P3)";
        self.change(sql, &[&name, &email, &active]).await
    }

    pub async fn update(&self, c: Customer) -> Result<bool, WebError> {
        let sql = "UPDATE customers SET name = @P2, email = @P3, active = @P4, version += 1
                   WHERE id = @P1 AND version = @P5";
        let params: [&dyn ToSql; 5] = [&c.id, &c.name, &c.email, &c.active, &c.version];
        Ok(self.execute(sql, &params).await? == 1)
    }

    pub async fn delete(&self, id: i32) -> Result<(), WebError> {
        self.change("DELETE FROM customers WHERE id = @P1", &[&id])
            .await
    }

    pub async fn import(&self, all: &[(String, String)]) -> Result<usize, WebError> {
        let places: Vec<_> = (0..all.len())
            .map(|n| format!("(@P{}, @P{})", n * 2 + 1, n * 2 + 2))
            .collect();
        // The lock keeps two people from importing the same ones at once.
        let sql = format!(
            "INSERT INTO customers (name, email, active)
             SELECT v.name, v.email, 1 FROM (VALUES {}) v (name, email)
             WHERE NOT EXISTS (SELECT 1 FROM customers c WITH (TABLOCKX, HOLDLOCK)
                               WHERE LOWER(c.email) = LOWER(v.email))",
            places.join(", ")
        );
        let params: Vec<&dyn ToSql> = all
            .iter()
            .flat_map(|(name, email)| [name as &dyn ToSql, email as &dyn ToSql])
            .collect();
        Ok(self.execute(&sql, &params).await? as usize)
    }

    pub async fn delete_several(&self, ids: &[i32]) -> Result<Vec<String>, WebError> {
        let places: Vec<_> = (1..=ids.len()).map(|n| format!("@P{n}")).collect();
        let sql = format!(
            "DELETE FROM customers OUTPUT deleted.name WHERE id IN ({})",
            places.join(", ")
        );
        let params: Vec<&dyn ToSql> = ids.iter().map(|id| id as &dyn ToSql).collect();
        let rows = self.rows(&sql, &params).await?;
        rows.iter().map(|row| column(row, "name")).collect()
    }

    /// Runs a statement and returns how many rows it changed. The same as in
    /// [`Self::rows`], it can run more than once.
    fn execute<'a>(&'a self, sql: &'a str, params: &'a [&'a dyn ToSql]) -> Query<'a, u64> {
        self.execute_within(QUERY_TIME, sql, params)
    }

    fn execute_within<'a>(
        &'a self,
        limit: Duration,
        sql: &'a str,
        params: &'a [&'a dyn ToSql],
    ) -> Query<'a, u64> {
        Box::pin(async move {
            let mut attempt = 1;
            loop {
                let mut client = self.client().await?;
                match in_time(limit, client.execute(sql, params)).await {
                    Err(error) if try_again(&error, attempt) => attempt += 1,
                    result => return Ok(result?.total()),
                }
            }
        })
    }

    pub async fn has_users(&self) -> Result<bool, WebError> {
        Ok(!self
            .rows("SELECT TOP 1 id FROM users", &[])
            .await?
            .is_empty())
    }

    pub async fn create_first_user(
        &self,
        name: &str,
        email: &str,
        hash: &str,
    ) -> Result<bool, WebError> {
        // The lock keeps two simultaneous requests from both being the first.
        let sql = "INSERT INTO users (name, email, password_hash, role)
                   SELECT @P1, @P2, @P3, 'admin'
                   WHERE NOT EXISTS (SELECT 1 FROM users WITH (TABLOCKX, HOLDLOCK))";
        Ok(self.execute(sql, &[&name, &email, &hash]).await? == 1)
    }

    pub async fn create_user(
        &self,
        name: &str,
        email: &str,
        role: Role,
    ) -> Result<Option<i32>, WebError> {
        let sql = "INSERT INTO users (name, email, password_hash, role)
                   OUTPUT INSERTED.id
                   SELECT @P1, @P2, '', @P3
                   WHERE NOT EXISTS (SELECT 1 FROM users WITH (UPDLOCK, HOLDLOCK) WHERE email = @P2)";
        let rows = self.rows(sql, &[&name, &email, &role.name()]).await?;
        rows.first().map(|row| column(row, "id")).transpose()
    }

    pub async fn list_users(&self) -> Result<Vec<User>, WebError> {
        let sql = "SELECT id, name, email, role, active, emails, emails_new, emails_due, version FROM users ORDER BY name, id";
        self.rows(sql, &[]).await?.iter().map(user).collect()
    }

    pub async fn get_user(&self, id: i32) -> Result<User, WebError> {
        let sql = "SELECT id, name, email, role, active, emails, emails_new, emails_due, version FROM users WHERE id = @P1";
        user(
            self.rows(sql, &[&id])
                .await?
                .first()
                .ok_or(WebError::NotFound)?,
        )
    }

    pub async fn update_user(&self, user: &User) -> Result<UserSaved, WebError> {
        // The lock keeps two administrators from removing each other at once.
        let sql = "SET NOCOUNT, XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   DECLARE @version INT, @taken BIT, @admins INT;
                   SELECT @version = MAX(CASE WHEN id = @P1 THEN version END),
                          @taken = MAX(CASE WHEN id <> @P1 AND email = @P3 THEN 1 ELSE 0 END),
                          @admins = SUM(CASE WHEN id <> @P1 AND role = 'admin' AND active = 1 THEN 1 ELSE 0 END)
                   FROM users WITH (TABLOCKX, HOLDLOCK);
                   DECLARE @result NVARCHAR(10) = CASE
                       WHEN @version IS NULL THEN 'missing'
                       WHEN @version <> @P6 THEN 'outdated'
                       WHEN @taken = 1 THEN 'taken'
                       WHEN @admins = 0 AND (@P4 <> 'admin' OR @P5 = 0) THEN 'last'
                       ELSE 'yes' END;
                   IF @result = 'yes'
                   BEGIN
                       UPDATE users SET name = @P2, email = @P3, role = @P4, active = @P5, version += 1
                       WHERE id = @P1;
                       IF @P5 = 0
                       BEGIN
                           DELETE FROM sessions WHERE user_id = @P1;
                           DELETE FROM password_links WHERE user_id = @P1;
                       END;
                   END;
                   COMMIT;
                   SELECT @result AS result;";
        let role = user.role.name();
        let params: [&dyn ToSql; 6] = [
            &user.id,
            &user.name,
            &user.email,
            &role,
            &user.active,
            &user.version,
        ];
        let rows = self.rows(sql, &params).await?;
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
        let sql =
            "UPDATE users SET emails = @P2, emails_new = @P3, emails_due = @P4 WHERE id = @P1";
        let Emails { changes, new, due } = emails;
        self.change(sql, &[&user_id, &changes, &new, &due]).await
    }

    pub async fn find_login(&self, email: &str) -> Result<Option<(User, String)>, WebError> {
        let sql = "SELECT id, name, email, role, active, emails, emails_new, emails_due, version, password_hash FROM users WHERE email = @P1";
        let rows = self.rows(sql, &[&email]).await?;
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
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   UPDATE users SET password_hash = @P2 WHERE id = @P1;
                   DELETE FROM sessions WHERE user_id = @P1 AND digest <> @P3;
                   DELETE FROM password_links WHERE user_id = @P1;
                   COMMIT;";
        self.execute(sql, &[&user_id, &hash, &keep]).await?;
        Ok(())
    }

    pub async fn create_password_link(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   DELETE FROM password_links WHERE user_id = @P2 OR expires_at <= SYSUTCDATETIME();
                   INSERT INTO password_links (digest, user_id, expires_at)
                   VALUES (@P1, @P2, DATEADD(SECOND, @P3, SYSUTCDATETIME()));
                   COMMIT;";
        self.execute(sql, &[&digest, &user_id, &(duration.as_secs() as i32)])
            .await?;
        Ok(())
    }

    pub async fn password_link_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let sql = "SELECT u.id, u.name, u.email, u.role, u.active, u.emails, u.emails_new,
                          u.emails_due, u.version
                   FROM password_links l JOIN users u ON u.id = l.user_id
                   WHERE l.digest = @P1 AND l.expires_at > SYSUTCDATETIME() AND u.active = 1";
        self.rows(sql, &[&digest])
            .await?
            .first()
            .map(user)
            .transpose()
    }

    pub async fn use_password_link(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        // Deleting it is what decides who used it, if there are two at once.
        let sql = "DELETE l OUTPUT u.id, u.name, u.email, u.role, u.active, u.emails, u.emails_new,
                          u.emails_due, u.version
                   FROM password_links l JOIN users u ON u.id = l.user_id
                   WHERE l.digest = @P1 AND l.expires_at > SYSUTCDATETIME() AND u.active = 1";
        self.rows(sql, &[&digest])
            .await?
            .first()
            .map(user)
            .transpose()
    }

    pub async fn create_session(
        &self,
        digest: &[u8],
        user_id: i32,
        duration: Duration,
    ) -> Result<(), WebError> {
        let sql = "DELETE FROM sessions WHERE expires_at <= SYSUTCDATETIME();
                   INSERT INTO sessions (digest, user_id, expires_at)
                   VALUES (@P1, @P2, DATEADD(SECOND, @P3, SYSUTCDATETIME()))";
        self.execute(sql, &[&digest, &user_id, &(duration.as_secs() as i32)])
            .await?;
        Ok(())
    }

    pub async fn session_user(&self, digest: &[u8]) -> Result<Option<User>, WebError> {
        let sql = "SELECT u.id, u.name, u.email, u.role, u.active, u.emails, u.emails_new,
                          u.emails_due, u.version
                   FROM sessions s JOIN users u ON u.id = s.user_id
                   WHERE s.digest = @P1 AND s.expires_at > SYSUTCDATETIME() AND u.active = 1";
        self.rows(sql, &[&digest])
            .await?
            .first()
            .map(user)
            .transpose()
    }

    pub async fn count_other_sessions(&self, user: i32, this: &[u8]) -> Result<usize, WebError> {
        let sql = "SELECT COUNT(*) AS n FROM sessions
                   WHERE user_id = @P1 AND digest <> @P2 AND expires_at > SYSUTCDATETIME()";
        let rows = self.rows(sql, &[&user, &this]).await?;
        let count: i32 = column(rows.first().ok_or(WebError::NotFound)?, "n")?;
        Ok(count as usize)
    }

    pub async fn delete_other_sessions(&self, user: i32, this: &[u8]) -> Result<(), WebError> {
        let sql = "DELETE FROM sessions WHERE user_id = @P1 AND digest <> @P2";
        self.execute(sql, &[&user, &this]).await.map(drop)
    }

    pub async fn delete_session(&self, digest: &[u8]) -> Result<(), WebError> {
        self.execute("DELETE FROM sessions WHERE digest = @P1", &[&digest])
            .await?;
        Ok(())
    }
}

/// Gives up on a query that takes too long. The driver discards its connection.
async fn in_time<T, E: std::fmt::Display>(
    limit: Duration,
    query: impl Future<Output = Result<T, E>>,
) -> Result<T, WebError> {
    let result = tokio::time::timeout(limit, query).await;
    result
        .map_err(|_| WebError::Busy("the query took too long".into()))?
        .map_err(internal)
}

/// Whether SQL Server undid a query because it and another were waiting for each other.
/// The other one goes on, so this one can start over.
fn try_again(error: &WebError, attempt: u32) -> bool {
    // At the start: further on there could be text that someone typed.
    let deadlock = matches!(error, WebError::Internal(text)
        if text.starts_with("TDS error: Sql Error: 1205:"));
    if deadlock && attempt < 3 {
        tracing::warn!("deadlock: trying again");
    }
    deadlock && attempt < 3
}

fn internal(error: impl ToString) -> WebError {
    WebError::Internal(error.to_string())
}

fn column<T: for<'a> mssql_rs::FromSql<'a>>(row: &Row, name: &str) -> Result<T, WebError> {
    let value = row.try_get(name).map_err(internal)?;
    value.ok_or_else(|| internal(format!("column {name} is NULL")))
}

fn user(row: &Row) -> Result<User, WebError> {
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

fn customer(row: &Row) -> Result<Customer, WebError> {
    Ok(Customer {
        id: column(row, "id")?,
        name: column(row, "name")?,
        email: column(row, "email")?,
        active: column(row, "active")?,
        version: column(row, "version")?,
    })
}

/// Searches for the text as it is: `%`, `_` and `[` lose their special meaning.
fn like_pattern(text: &str) -> String {
    let mut pattern = String::from("%");
    for c in text.chars() {
        if matches!(c, '%' | '_' | '[' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

async fn create_database(settings: &Settings) -> Result<(), String> {
    let mut client = Client::connect(&settings.config("master")?)
        .await
        .map_err(|e| e.to_string())?;
    let sql = "IF DB_ID(@P1) IS NULL
               BEGIN
                   DECLARE @sql NVARCHAR(300) = N'CREATE DATABASE ' + QUOTENAME(@P1);
                   EXEC (@sql);
               END";
    client
        .execute(sql, &[&settings.database])
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Applies the pending migrations. The lock keeps two copies of the
/// application from doing it at the same time.
async fn migrate(client: &mut Client, sample_data: bool) -> mssql_rs::Result<()> {
    let sql = "SET XACT_ABORT ON;
        BEGIN TRANSACTION;
        EXEC sp_getapplock @Resource = 'zingy_migrations', @LockMode = 'Exclusive';
        IF OBJECT_ID('schema_migrations') IS NULL
            CREATE TABLE schema_migrations (
                name NVARCHAR(100) PRIMARY KEY,
                applied_at DATETIME2 NOT NULL DEFAULT SYSUTCDATETIME()
            );
        IF NOT EXISTS (SELECT 1 FROM schema_migrations WHERE name = @P1)
        BEGIN
            EXEC sp_executesql @P2;
            INSERT INTO schema_migrations (name) VALUES (@P1);
        END;
        COMMIT;";
    for (name, migration) in MIGRATIONS {
        if name == SAMPLE && !sample_data {
            continue;
        }
        client.execute(sql, &[&name, &migration]).await?;
    }
    Ok(())
}

#[cfg(test)]
impl Store {
    /// Runs a query that never ends in time.
    pub async fn slow_query(&self) -> Result<(), WebError> {
        self.rows("WAITFOR DELAY '00:01:00'", &[]).await.map(drop)
    }

    /// Locks two users, one after the other. In opposite orders, they get stuck.
    pub async fn lock_in_order(&self, first: i32, second: i32) -> Result<(), WebError> {
        let sql = "SET XACT_ABORT ON;
                   BEGIN TRANSACTION;
                   UPDATE users SET name = name WHERE id = @P1;
                   WAITFOR DELAY '00:00:00.500';
                   UPDATE users SET name = name WHERE id = @P2;
                   COMMIT;";
        // SQL Server can take 5 seconds to notice, the same as the limit of the tests.
        self.execute_within(FILE_TIME, sql, &[&first, &second])
            .await
            .map(drop)
    }

    /// Closes every connection from the server, as when it restarts.
    pub async fn cut_connections(settings: &Settings) -> Result<(), String> {
        let sql = "DECLARE @sql NVARCHAR(MAX) = N'';
                   SELECT @sql += CONCAT(N'KILL ', session_id, N';')
                   FROM sys.dm_exec_sessions WHERE database_id = DB_ID(@P1) AND session_id <> @@SPID;
                   EXEC (@sql);";
        let config = settings.config("master")?;
        let mut client = Client::connect(&config).await.map_err(|e| e.to_string())?;
        client
            .execute(sql, &[&settings.database])
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Deletes the test database.
    pub async fn drop_database(settings: &Settings) -> Result<(), String> {
        assert!(settings.database.starts_with("zingy_test_"));
        let mut client = Client::connect(&settings.config("master")?)
            .await
            .map_err(|e| e.to_string())?;
        let name = &settings.database;
        let sql = format!(
            "ALTER DATABASE [{name}] SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE [{name}];"
        );
        client.simple_query(sql).await.map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chooses_how_to_connect() {
        let name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into());
        let own = format!(r"{}\SQLEXPRESS", name.to_lowercase());
        let cases = [
            (r".\SQLEXPRESS", None, r"lpc:.\SQLEXPRESS"),
            (own.as_str(), None, r"lpc:.\SQLEXPRESS"),
            (r"localhost\SQLEXPRESS", None, r"lpc:.\SQLEXPRESS"),
            (".", None, "lpc:."),
            ("localhost", None, "tcp:localhost,1433"),
            (r"localhost\SQLEXPRESS", Some(1500), "tcp:localhost,1500"),
            ("db.example.com", None, "tcp:db.example.com,1433"),
            (r"other\SQLEXPRESS", None, r"tcp:other\SQLEXPRESS"),
        ];
        for (host, port, expected) in cases {
            let (host, database) = (host.to_owned(), String::new());
            let settings = Settings {
                host,
                port,
                database,
                login: None,
                trust_cert: false,
                sample_data: false,
            };
            let config = settings.config("x").unwrap();
            assert_eq!(config.datasource_string(), expected, "{}", settings.host);
        }
    }
}
