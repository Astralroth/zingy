use crate::{Database, WebError};
use sha2::{Digest, Sha256};
use std::time::Duration;

/// The tables of your application, in steps that are applied in order and once each.
///
/// ```no_run
/// use zingy::{Database, Migrations, WebError};
///
/// const MIGRATIONS: &[(&str, &str)] = &[
///     ("001_tasks", "CREATE TABLE tasks (id INT PRIMARY KEY)"),
///     // Better in files: include_str!("../migrations/002_done.sql")
///     ("002_done", "ALTER TABLE tasks ADD done INT"),
/// ];
///
/// async fn prepare(db: &Database) -> Result<(), WebError> {
///     Migrations::new(MIGRATIONS).run(db).await
/// }
/// ```
///
/// Never edit one that has already run: add another at the end of the list.
///
/// Each migration can have several statements, and goes in a transaction: if it fails, nothing
/// of it is kept. **MySQL is different**: it saves everything so far on each `CREATE`, `ALTER` or
/// `DROP`. There, one that fails after any of them is left half done, and nothing else runs until
/// someone repairs it, as the error explains. Give each of those statements its own migration.
/// The same happens in the others if a migration has its own `COMMIT`.
///
/// In SQL Server, lines with only `GO` separate batches, as in its own tools.
///
/// What has been applied is kept in the table `zingy_migrations`, in the default schema of the
/// connection. The lock that makes the other copies wait belongs to the connection too: a proxy
/// that shares connections between transactions, as PgBouncer can, would break it.
pub struct Migrations {
    /// Whose they are. Each owner has its own history.
    owner: &'static str,
    list: Vec<(&'static str, Sql)>,
}

/// The same migration for each kind of database. Empty where there is nothing to do.
#[derive(Clone, Copy)]
// Each kind is only read with its feature.
#[allow(dead_code)]
pub(crate) struct Sql {
    pub postgres: &'static str,
    pub mysql: &'static str,
    pub sqlserver: &'static str,
}

impl Sql {
    /// The text for this database, the same whatever Git or an editor did to the file on Windows.
    fn text(self, db: &Database) -> String {
        let sql = match db {
            #[cfg(feature = "postgres")]
            Database::Postgres(_) => self.postgres,
            #[cfg(feature = "mysql")]
            Database::MySql(_) => self.mysql,
            #[cfg(feature = "sqlserver")]
            Database::SqlServer(_) => self.sqlserver,
        };
        sql.trim_start_matches('\u{feff}').replace("\r\n", "\n")
    }
}

/// The owner of the migrations of the application.
const APPLICATION: &str = "app";

/// How often to look whether the other copy has finished.
const WAIT: Duration = Duration::from_millis(200);

/// A migration that has already started, as the table says.
struct Applied {
    name: String,
    checksum: String,
    finished: bool,
}

impl Migrations {
    /// The name and the SQL of each one, in order. Names have up to 100 characters.
    pub fn new(list: &[(&'static str, &'static str)]) -> Self {
        let same = |sql| Sql {
            postgres: sql,
            mysql: sql,
            sqlserver: sql,
        };
        Self {
            owner: APPLICATION,
            list: list.iter().map(|(name, sql)| (*name, same(*sql))).collect(),
        }
    }

    /// The ones of a part of Zingy, apart from those of the application.
    // Without any part that keeps something, nobody uses it.
    #[allow(dead_code)]
    pub(crate) fn of_zingy(owner: &'static str, list: &[(&'static str, Sql)]) -> Self {
        Self {
            owner,
            list: list.to_vec(),
        }
    }

    /// Applies the ones that are missing, and stops at the first that fails. Call it when the
    /// application starts, before serving. If several copies start at once, one applies them
    /// and the others wait.
    ///
    /// It also fails, without applying any, if:
    /// - one that was applied has been edited since;
    /// - a new one comes before others already applied;
    /// - there are new ones, and one that was applied is no longer in the list, as when its name
    ///   changes. Without new ones it is only a warning in the log, so that you can go back to
    ///   the previous version of the application.
    pub async fn run(&self, db: &Database) -> Result<(), WebError> {
        // What the drivers keep while they work is large: without the box, it could
        // overflow the stack.
        Box::pin(async {
            self.check_names().map_err(WebError::Internal)?;
            let mut connection = Connection::open(db).await?;
            let result = self.apply(db, &mut connection).await;
            connection.close().await;
            result.map_err(WebError::Internal)
        })
        .await
    }

    fn check_names(&self) -> Result<(), String> {
        for (i, (name, _)) in self.list.iter().enumerate() {
            if name.is_empty() || name.chars().count() > 100 {
                return Err(format!(
                    "the name of a migration needs from 1 to 100 characters: \"{name}\""
                ));
            }
            if self.list[..i].iter().any(|(other, _)| other == name) {
                return Err(format!("two migrations are called \"{name}\""));
            }
        }
        Ok(())
    }

    async fn apply(&self, db: &Database, connection: &mut Connection) -> Result<(), String> {
        let mut waiting = false;
        while !connection.try_lock().await? {
            if !waiting {
                tracing::info!("another copy of the application is applying the migrations");
                waiting = true;
            }
            tokio::time::sleep(WAIT).await;
        }
        connection.create_table().await?;
        let applied = connection.applied(self.owner).await?;
        let list: Vec<_> = self
            .list
            .iter()
            .map(|(name, sql)| (*name, sql.text(db)))
            .collect();
        for (name, sql) in self.pending(&list, &applied)? {
            if let Err(error) = self.apply_one(connection, name, sql).await {
                let _ = connection.rollback().await;
                let applied = connection.applied(self.owner).await;
                let half = applied.is_ok_and(|all| all.iter().any(|a| a.name == name));
                let half = if half { ". Part of it was kept" } else { "" };
                return Err(format!("{} failed: {error}{half}", self.called(name)));
            }
            tracing::info!("{} applied", self.called(name));
        }
        Ok(())
    }

    /// The ones to apply, if what has already been applied agrees with the list.
    fn pending<'a>(
        &self,
        list: &'a [(&'static str, String)],
        applied: &[Applied],
    ) -> Result<Vec<(&'static str, &'a str)>, String> {
        if let Some(half) = applied.iter().find(|a| !a.finished) {
            return Err(format!(
                "{} was left half done. Finish or undo by hand what it does. Then, in its row of \
                 the table zingy_migrations, set `finished` to 1 if you finished it, or delete \
                 the row if you undid it",
                self.called(&half.name)
            ));
        }
        let mut pending: Vec<(&'static str, &'a str)> = Vec::new();
        for (name, sql) in list {
            let Some(before) = applied.iter().find(|a| a.name == *name) else {
                pending.push((name, sql));
                continue;
            };
            if before.checksum != checksum(sql) {
                return Err(format!(
                    "{} has been edited after being applied. Leave it as it was, and put the \
                     change in a new one",
                    self.called(name)
                ));
            }
            if let Some((new, _)) = pending.first() {
                return Err(format!(
                    "{} is new, but comes before \"{name}\", which was already applied. Put it \
                     at the end",
                    self.called(new)
                ));
            }
        }
        let gone = |a: &&Applied| list.iter().all(|(name, _)| *name != a.name);
        if let Some(gone) = applied.iter().find(gone) {
            let gone = self.called(&gone.name);
            if let Some((new, _)) = pending.first() {
                return Err(format!(
                    "{gone} was applied, but is no longer in the list, so \"{new}\" can't be \
                     applied after it. Did its name change?"
                ));
            }
            tracing::warn!(
                "{gone} was applied, but is not in the list: is this an older version of the \
                 application?"
            );
        }
        Ok(pending)
    }

    /// The row goes first and is finished last. If something saves the changes in between, such
    /// as each `CREATE` in MySQL, it is saved too, and tells that the rest is missing.
    async fn apply_one(
        &self,
        connection: &mut Connection,
        name: &str,
        sql: &str,
    ) -> Result<(), String> {
        connection.begin().await?;
        let start = "INSERT INTO zingy_migrations (owner, name, checksum, finished)
                     VALUES (@P1, @P2, @P3, 0)";
        let values = [self.owner, name, &checksum(sql)];
        connection.change(start, &values).await?;
        connection.batches(sql).await?;
        let finish = "UPDATE zingy_migrations SET finished = 1 WHERE owner = @P1 AND name = @P2";
        if connection.change(finish, &[self.owner, name]).await? != 1 {
            return Err("it can't have a ROLLBACK of its own".into());
        }
        connection.commit().await
    }

    fn called(&self, name: &str) -> String {
        if self.owner == APPLICATION {
            format!("the migration \"{name}\"")
        } else {
            format!("the migration \"{name}\" of \"{}\"", self.owner)
        }
    }
}

fn checksum(sql: &str) -> String {
    let digest = Sha256::digest(sql);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn text(error: impl ToString) -> String {
    error.to_string()
}

/// A connection taken out of the pool for good. The lock belongs to it, and so does whatever
/// the migrations set, so it is closed at the end. If the application gives up halfway, it is
/// closed too, and the server undoes what was pending and releases the lock.
enum Connection {
    #[cfg(feature = "postgres")]
    Postgres {
        client: sqlx::PgConnection,
        /// Where it looks for the tables. The files of `pg_dump` change it.
        search_path: String,
    },
    #[cfg(feature = "mysql")]
    MySql(sqlx::MySqlConnection),
    #[cfg(feature = "sqlserver")]
    SqlServer(Box<mssql_rs::Client>),
}

impl Connection {
    async fn open(db: &Database) -> Result<Self, WebError> {
        fn busy(error: impl ToString) -> WebError {
            WebError::Busy(format!(
                "no connection to the database: {}",
                error.to_string()
            ))
        }
        Ok(match db {
            #[cfg(feature = "postgres")]
            Database::Postgres(pool) => {
                let mut client = pool.acquire().await.map_err(busy)?.detach();
                let search_path = sqlx::query_scalar("SELECT current_setting('search_path')")
                    .fetch_one(&mut client)
                    .await
                    .map_err(busy)?;
                Self::Postgres {
                    client,
                    search_path,
                }
            }
            #[cfg(feature = "mysql")]
            Database::MySql(pool) => Self::MySql(pool.acquire().await.map_err(busy)?.detach()),
            #[cfg(feature = "sqlserver")]
            Database::SqlServer(pool) => {
                let client = pool.get().await.map_err(busy)?;
                Self::SqlServer(Box::new(mssql_rs::PooledConnection::take(client)))
            }
        })
    }

    /// Closing it also releases the lock.
    async fn close(self) {
        // If it is already broken, the server has closed it.
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => drop(sqlx::Connection::close(client).await),
            #[cfg(feature = "mysql")]
            Self::MySql(client) => drop(sqlx::Connection::close(client).await),
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(mut client) => drop(client.inner_mut().close_connection().await),
        }
    }

    /// Takes the lock, if nobody has it. It doesn't wait in the server, where a limit on the
    /// time of a query could end it.
    async fn try_lock(&mut self) -> Result<bool, String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => {
                // Any number does, if nobody else uses it.
                sqlx::query_scalar("SELECT pg_try_advisory_lock(7249610234)")
                    .fetch_one(client)
                    .await
                    .map_err(text)
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                // These locks are of the whole server, and their names have up to 64 characters.
                let sql = "SELECT GET_LOCK(CONCAT('zingy_migrations_', SHA1(DATABASE())), 0)";
                let taken: Option<i64> = sqlx::query_scalar(sql)
                    .fetch_one(client)
                    .await
                    .map_err(text)?;
                Ok(taken.ok_or("the server can't give the lock")? == 1)
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                let sql = "DECLARE @result INT;
                    EXEC @result = sp_getapplock @Resource = 'zingy_migrations',
                        @LockMode = 'Exclusive', @LockOwner = 'Session', @LockTimeout = 0;
                    SELECT @result AS result;";
                let rows = client.simple_query(sql).await.map_err(text)?;
                let rows = rows.into_first_result();
                match rows.first().and_then(|row| row.get("result")) {
                    Some(0 | 1) => Ok(true),
                    Some(-1) => Ok(false),
                    other => Err(format!("the server can't give the lock: {other:?}")),
                }
            }
        }
    }

    async fn create_table(&mut self) -> Result<(), String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => {
                // `IF NOT EXISTS` would leave a notice in the log each time.
                let sql = "SELECT EXISTS (SELECT 1 FROM pg_tables
                           WHERE schemaname = current_schema() AND tablename = 'zingy_migrations')";
                let query = sqlx::query_scalar(sql).fetch_one(&mut *client);
                if query.await.map_err(text)? {
                    return Ok(());
                }
                let sql = "CREATE TABLE zingy_migrations (
                               owner      VARCHAR(50) NOT NULL,
                               name       VARCHAR(100) NOT NULL,
                               checksum   CHAR(64) NOT NULL,
                               finished   SMALLINT NOT NULL,
                               applied_at TIMESTAMPTZ NOT NULL DEFAULT now(),
                               PRIMARY KEY (owner, name)
                           )";
                let result = sqlx::raw_sql(sql).execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                // The collation, so that two names are the same only if they are written the
                // same. The engine, for the transactions.
                let sql = "CREATE TABLE IF NOT EXISTS zingy_migrations (
                               owner      VARCHAR(50) NOT NULL,
                               name       VARCHAR(100) NOT NULL,
                               checksum   CHAR(64) NOT NULL,
                               finished   SMALLINT NOT NULL,
                               applied_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                               PRIMARY KEY (owner, name)
                           ) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_bin";
                let result = sqlx::raw_sql(sql).execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                // With its schema: without it, it would also find the one of `dbo`.
                let sql = "IF OBJECT_ID(QUOTENAME(SCHEMA_NAME()) + '.zingy_migrations') IS NULL
                           CREATE TABLE zingy_migrations (
                               owner      NVARCHAR(50) COLLATE Latin1_General_BIN2 NOT NULL,
                               name       NVARCHAR(100) COLLATE Latin1_General_BIN2 NOT NULL,
                               checksum   CHAR(64) NOT NULL,
                               finished   SMALLINT NOT NULL,
                               applied_at DATETIME2 NOT NULL DEFAULT SYSUTCDATETIME(),
                               PRIMARY KEY (owner, name)
                           )";
                client.execute(sql, &[]).await.map(drop).map_err(text)
            }
        }
    }

    async fn applied(&mut self, owner: &str) -> Result<Vec<Applied>, String> {
        #[cfg(any(feature = "postgres", feature = "mysql"))]
        let from_tuple = |(name, checksum, finished): (String, String, i16)| Applied {
            name,
            checksum,
            finished: finished != 0,
        };
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => {
                let sql = "SELECT name, checksum, finished FROM zingy_migrations WHERE owner = $1";
                let rows = sqlx::query_as(sql).bind(owner).fetch_all(client).await;
                Ok(rows.map_err(text)?.into_iter().map(from_tuple).collect())
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                let sql = "SELECT name, checksum, finished FROM zingy_migrations WHERE owner = ?";
                let rows = sqlx::query_as(sql).bind(owner).fetch_all(client).await;
                Ok(rows.map_err(text)?.into_iter().map(from_tuple).collect())
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                let sql = "SELECT name, checksum, finished FROM zingy_migrations WHERE owner = @P1";
                let rows = client.query(sql, &[&owner]).await.map_err(text)?;
                let read = |row: &mssql_rs::Row| {
                    Some(Applied {
                        name: row.get("name")?,
                        checksum: row.get("checksum")?,
                        finished: row.get::<i16, _>("finished")? != 0,
                    })
                };
                let rows: Option<_> = rows.into_first_result().iter().map(read).collect();
                rows.ok_or_else(|| "the table zingy_migrations has other columns".into())
            }
        }
    }

    async fn begin(&mut self) -> Result<(), String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => {
                let result = sqlx::raw_sql("BEGIN").execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                let result = sqlx::raw_sql("START TRANSACTION").execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                // Without XACT_ABORT, it would go on after some errors.
                let sql = "SET XACT_ABORT ON; BEGIN TRANSACTION;";
                client.execute(sql, &[]).await.map(drop).map_err(text)
            }
        }
    }

    async fn commit(&mut self) -> Result<(), String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => {
                let result = sqlx::raw_sql("COMMIT").execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                let result = sqlx::raw_sql("COMMIT").execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                // They can be nested, and a migration can open one more or close this one.
                let sql = "WHILE @@TRANCOUNT > 0 COMMIT;";
                client.execute(sql, &[]).await.map(drop).map_err(text)
            }
        }
    }

    async fn rollback(&mut self) -> Result<(), String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres {
                client,
                search_path,
            } => {
                let result = sqlx::raw_sql("ROLLBACK").execute(&mut *client).await;
                result.map_err(text)?;
                restore(client, search_path).await
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                let result = sqlx::raw_sql("ROLLBACK").execute(client).await;
                result.map(drop).map_err(text)
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                let sql = "IF @@TRANCOUNT > 0 ROLLBACK;";
                client.execute(sql, &[]).await.map(drop).map_err(text)
            }
        }
    }

    /// Runs the text of a migration.
    async fn batches(&mut self, sql: &str) -> Result<(), String> {
        if sql.trim().is_empty() {
            return Ok(());
        }
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres {
                client,
                search_path,
            } => {
                let sql = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
                sql.execute(&mut *client).await.map_err(text)?;
                restore(client, search_path).await
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                let sql = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
                sql.execute(client).await.map(drop).map_err(text)
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                for batch in split_batches(sql)? {
                    client.execute(batch, &[]).await.map_err(text)?;
                }
                Ok(())
            }
        }
    }

    /// Runs a statement of ours and returns how many rows it changed. Its values are `@P1`,
    /// `@P2`… in order and once each.
    async fn change(&mut self, sql: &str, values: &[&str]) -> Result<u64, String> {
        match self {
            #[cfg(feature = "postgres")]
            Self::Postgres { client, .. } => {
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql.replace("@P", "$")));
                for value in values {
                    query = query.bind(*value);
                }
                let result = query.execute(client).await.map_err(text)?;
                Ok(result.rows_affected())
            }
            #[cfg(feature = "mysql")]
            Self::MySql(client) => {
                let sql = (1..=values.len())
                    .fold(sql.to_owned(), |sql, i| sql.replace(&format!("@P{i}"), "?"));
                let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
                for value in values {
                    query = query.bind(*value);
                }
                let result = query.execute(client).await.map_err(text)?;
                Ok(result.rows_affected())
            }
            #[cfg(feature = "sqlserver")]
            Self::SqlServer(client) => {
                // Asked for, because a migration can turn off the count with NOCOUNT.
                let sql = format!("{sql}; SELECT @@ROWCOUNT AS changed;");
                let values: Vec<_> = values.iter().map(|v| v as &dyn mssql_rs::ToSql).collect();
                let rows = client.query(sql, &values).await.map_err(text)?;
                let rows = rows.into_first_result();
                let changed: Option<i32> = rows.first().and_then(|row| row.get("changed"));
                Ok(changed.unwrap_or(0).unsigned_abs().into())
            }
        }
    }
}

/// Looks for the tables again where the application does.
#[cfg(feature = "postgres")]
async fn restore(client: &mut sqlx::PgConnection, search_path: &str) -> Result<(), String> {
    let sql = sqlx::query("SELECT set_config('search_path', $1, false)").bind(search_path);
    sql.execute(client).await.map(drop).map_err(text)
}

/// Splits it at the lines that only say `GO`, which SQL Server doesn't know: its tools do this.
/// The ones inside a text or a comment are part of it.
#[cfg(feature = "sqlserver")]
fn split_batches(sql: &str) -> Result<Vec<&str>, String> {
    /// What the end of a line can leave open.
    enum Open {
        Nothing,
        /// A text or a name in quotes, until this character.
        Quote(char),
        /// Comments inside comments.
        Comment(u32),
    }
    let mut batches = Vec::new();
    let (mut start, mut position) = (0, 0);
    let mut open = Open::Nothing;
    for line in sql.split_inclusive('\n') {
        let line_start = position;
        position += line.len();
        if matches!(open, Open::Nothing) {
            let code = line.split("--").next().unwrap_or_default();
            let mut words = code.split_whitespace();
            if words.next().is_some_and(|w| w.eq_ignore_ascii_case("GO")) {
                match (words.next(), words.next()) {
                    (None, _) => {
                        batches.push(&sql[start..line_start]);
                        start = position;
                        continue;
                    }
                    (Some(count), None) if count.parse::<u32>().is_ok() => {
                        return Err(format!("repeating with GO {count} is not supported"));
                    }
                    _ => {}
                }
            }
        }
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            let next = chars.peek().copied();
            match open {
                Open::Nothing => match (c, next) {
                    ('-', Some('-')) => break,
                    ('/', Some('*')) => {
                        chars.next();
                        open = Open::Comment(1);
                    }
                    ('\'' | '"', _) => open = Open::Quote(c),
                    ('[', _) => open = Open::Quote(']'),
                    _ => {}
                },
                // A doubled one is part of the text.
                Open::Quote(end) if c == end && next == Some(end) => drop(chars.next()),
                Open::Quote(end) if c == end => open = Open::Nothing,
                Open::Quote(_) => {}
                Open::Comment(depth) => match (c, next) {
                    ('/', Some('*')) => {
                        chars.next();
                        open = Open::Comment(depth + 1);
                    }
                    ('*', Some('/')) => {
                        chars.next();
                        open = match depth {
                            1 => Open::Nothing,
                            _ => Open::Comment(depth - 1),
                        };
                    }
                    _ => {}
                },
            }
        }
    }
    batches.push(&sql[start..]);
    batches.retain(|batch| !batch.trim().is_empty());
    Ok(batches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_database::{self, count, run};

    const TABLE: (&str, &str) = ("001_tasks", "CREATE TABLE tasks (id INT PRIMARY KEY);");
    /// Twice, it would leave twice as many rows or fail.
    const ROWS: (&str, &str) = (
        "002_año'; DROP TABLE tasks; --",
        "INSERT INTO tasks (id) VALUES (1);\nINSERT INTO tasks (id) VALUES (2);\n",
    );

    fn applied(name: &str, sql: &str, finished: bool) -> Applied {
        Applied {
            name: name.into(),
            checksum: checksum(sql),
            finished,
        }
    }

    /// What is pending of `a`, `b` and `c`, whose SQL is their own name.
    fn pending(applied: &[Applied]) -> Result<Vec<&'static str>, String> {
        let list = ["a", "b", "c"].map(|name| (name, name.to_owned()));
        let pending = Migrations::new(&[]).pending(&list, applied)?;
        Ok(pending.into_iter().map(|(name, _)| name).collect())
    }

    #[test]
    fn compares_the_list_with_what_was_applied() {
        let [a, b, c] = ["a", "b", "c"].map(|name| move || applied(name, name, true));
        assert_eq!(pending(&[]).unwrap(), ["a", "b", "c"]);
        assert_eq!(pending(&[b(), a()]).unwrap(), ["c"]);
        assert!(pending(&[a(), b(), c()]).unwrap().is_empty());
        // Back to the previous version of the application.
        let newer = applied("d", "d", true);
        assert!(pending(&[a(), b(), c(), newer]).unwrap().is_empty());

        let error = |applied: &[Applied]| pending(applied).unwrap_err();
        let gone = error(&[a(), applied("old", "b", true)]);
        assert!(gone.contains("\"old\"") && gone.contains("\"b\""), "{gone}");
        let before = error(&[a(), c()]);
        assert!(before.contains("\"b\" is new"), "{before}");
        let edited = error(&[a(), applied("b", "other", true)]);
        assert!(edited.contains("\"b\" has been edited"), "{edited}");
        let half = error(&[a(), applied("b", "b", false)]);
        assert!(half.contains("\"b\" was left half done"), "{half}");
    }

    #[test]
    fn needs_a_name_for_each_one() {
        let check = |names: &[&'static str]| {
            let list: Vec<_> = names.iter().map(|name| (*name, "")).collect();
            Migrations::new(&list).check_names()
        };
        assert!(check(&["a", "A", "ñ"]).is_ok());
        assert!(check(&["a", "b", "a"]).unwrap_err().contains("\"a\""));
        assert!(check(&[""]).is_err());
        assert!(check(&["ñ".repeat(100).leak()]).is_ok());
        assert!(check(&["ñ".repeat(101).leak()]).is_err());
    }

    #[cfg(feature = "sqlserver")]
    #[test]
    fn splits_at_go() {
        let split = |sql| split_batches(sql).unwrap();
        assert_eq!(split("a\nGO\nb"), ["a\n", "b"]);
        assert_eq!(split("go\na\n  Go -- end\nGO\nb\nGO"), ["a\n", "b\n"]);
        assert!(split(" \nGO\n").is_empty());
        for whole in [
            "a GO\nGOTO b\nGO away",
            "/* one /* two */\nGO\n*/",
            "'it''s\nGO\n'",
            "[a]]\nGO\n]",
            "\"a'\nGO\n\"",
        ] {
            assert_eq!(split(whole), [whole]);
        }
        // What is open in a comment of one line doesn't matter.
        assert_eq!(split("-- it's /*\nGO\nb"), ["-- it's /*\n", "b"]);
        assert!(split_batches("a\nGO 5\n").unwrap_err().contains("GO 5"));
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    #[ignore = "needs PostgreSQL"]
    async fn postgres() {
        test_database::postgres("migrations", |db| async move {
            passes_everything(&db, "SELECT pg_sleep(1)").await;
            undoes_a_failed_one(&db).await;
            works_after_changing_the_path(&db).await;
            respects_the_schema(&db).await;
        })
        .await;
    }

    #[cfg(feature = "mysql")]
    #[tokio::test]
    #[ignore = "needs MySQL"]
    async fn mysql() {
        test_database::mysql("migrations", |db| async move {
            passes_everything(&db, "SELECT SLEEP(1)").await;
            says_what_mysql_left_half_done(&db).await;
        })
        .await;
    }

    #[cfg(feature = "sqlserver")]
    #[tokio::test]
    #[ignore = "needs SQL Server"]
    async fn sql_server() {
        test_database::sql_server("migrations", |db| async move {
            passes_everything(&db, "WAITFOR DELAY '00:00:01'").await;
            undoes_a_failed_one(&db).await;
            separates_batches(&db).await;
        })
        .await;
    }

    async fn apply(db: &Database, list: &[(&'static str, &'static str)]) -> Result<(), String> {
        // If a lock was never released, it would wait forever.
        let migrations = Migrations::new(list);
        let result = tokio::time::timeout(Duration::from_secs(30), migrations.run(db)).await;
        result.expect("it never ends").map_err(text)
    }

    /// Leaves the database without tables.
    async fn clean(db: &Database, tables: &[&str]) {
        for table in tables.iter().chain(&["zingy_migrations"]) {
            run(db, &format!("DROP TABLE {table}")).await;
        }
    }

    async fn passes_everything(db: &Database, pause: &'static str) {
        applies_each_one_once(db).await;
        keeps_nothing_of_failed_rows(db).await;
        keeps_histories_apart(db).await;
        one_copy_applies_them(db, pause).await;
        waits_for_the_lock(db).await;
        releases_the_lock_if_it_gives_up(db, pause).await;
        notices_a_commit_or_rollback_inside(db).await;
    }

    async fn applies_each_one_once(db: &Database) {
        apply(db, &[]).await.unwrap();
        apply(db, &[TABLE]).await.unwrap();
        for _ in 0..2 {
            apply(db, &[TABLE, ROWS]).await.unwrap();
        }
        assert_eq!(count(db, "tasks").await, 2);
        assert_eq!(count(db, "zingy_migrations WHERE finished = 1").await, 2);

        // The same file as Windows and some editors leave it.
        let windows = format!("\u{feff}{}", ROWS.1.replace('\n', "\r\n"));
        apply(db, &[TABLE, (ROWS.0, windows.leak())]).await.unwrap();

        let edited = apply(db, &[(TABLE.0, "SELECT 1"), ROWS]).await;
        assert!(edited.unwrap_err().contains("edited"));
        let new = ("003_new", "DELETE FROM tasks");
        assert!(apply(db, &[TABLE, new, ROWS]).await.is_err());
        assert!(apply(db, &[TABLE, new]).await.is_err());
        // Without new ones it goes on.
        apply(db, &[TABLE]).await.unwrap();
        assert_eq!(count(db, "tasks").await, 2);
        clean(db, &["tasks"]).await;
    }

    /// The same in MySQL, because nothing in it saves the changes.
    async fn keeps_nothing_of_failed_rows(db: &Database) {
        let wrong = "INSERT INTO tasks (id) VALUES (3); INSERT INTO nowhere (id) VALUES (1);";
        let after = ("003_after", "DELETE FROM tasks");
        for _ in 0..2 {
            let list = [TABLE, ROWS, ("002_wrong", wrong), after];
            let error = apply(db, &list).await.unwrap_err();
            let both = error.contains("\"002_wrong\" failed") && error.contains("nowhere");
            assert!(both && !error.contains("Part of it"), "{error}");
            assert_eq!(count(db, "tasks").await, 2);
            assert_eq!(count(db, "zingy_migrations").await, 2);
        }
        let right = ("002_wrong", "INSERT INTO tasks (id) VALUES (3);");
        apply(db, &[TABLE, ROWS, right]).await.unwrap();
        assert_eq!(count(db, "tasks").await, 3);
        clean(db, &["tasks"]).await;
    }

    async fn keeps_histories_apart(db: &Database) {
        let sql = Sql {
            postgres: "CREATE TABLE of_zingy (one BOOLEAN)",
            mysql: "CREATE TABLE of_zingy (one DATETIME(6))",
            sqlserver: "CREATE TABLE of_zingy (one DATETIME2)",
        };
        // The same name as the one of the application.
        let zingy = Migrations::of_zingy("tests", &[(TABLE.0, sql)]);
        for _ in 0..2 {
            zingy.run(db).await.unwrap();
            apply(db, &[TABLE]).await.unwrap();
        }
        assert_eq!(count(db, "of_zingy").await + count(db, "tasks").await, 0);
        let wrong = Sql {
            postgres: "wrong",
            mysql: "wrong",
            sqlserver: "wrong",
        };
        let wrong = Migrations::of_zingy("tests", &[(TABLE.0, sql), ("2", wrong)]);
        let error = wrong.run(db).await.unwrap_err().to_string();
        assert!(error.contains("\"2\" of \"tests\""), "{error}");
        clean(db, &["of_zingy", "tasks"]).await;
    }

    async fn one_copy_applies_them(db: &Database, pause: &'static str) {
        let copies: Vec<_> = (0..4)
            .map(|_| {
                let db = db.clone();
                tokio::spawn(async move { apply(&db, &[TABLE, ("pause", pause), ROWS]).await })
            })
            .collect();
        for copy in copies {
            copy.await.unwrap().unwrap();
        }
        assert_eq!(count(db, "tasks").await, 2);
        clean(db, &["tasks"]).await;
    }

    async fn waits_for_the_lock(db: &Database) {
        let mut other = Connection::open(db).await.unwrap();
        assert!(other.try_lock().await.unwrap());
        let copy = tokio::spawn({
            let db = db.clone();
            async move { apply(&db, &[TABLE]).await }
        });
        tokio::time::sleep(WAIT * 5).await;
        assert!(!copy.is_finished());
        other.close().await;
        copy.await.unwrap().unwrap();
        clean(db, &["tasks"]).await;
    }

    async fn releases_the_lock_if_it_gives_up(db: &Database, pause: &'static str) {
        apply(db, &[TABLE]).await.unwrap();
        let slow = Migrations::new(&[TABLE, ("pause", pause)]);
        let limit = Duration::from_millis(500);
        assert!(tokio::time::timeout(limit, slow.run(db)).await.is_err());
        apply(db, &[TABLE, ROWS]).await.unwrap();
        clean(db, &["tasks"]).await;
    }

    async fn notices_a_commit_or_rollback_inside(db: &Database) {
        let commit = "INSERT INTO tasks (id) VALUES (3); COMMIT; INSERT INTO nowhere VALUES (1);";
        let list = [TABLE, ("commit", commit)];
        let error = apply(db, &list).await.unwrap_err();
        assert!(error.contains("Part of it was kept"), "{error}");
        let error = apply(db, &list).await.unwrap_err();
        assert!(error.contains("half done"), "{error}");
        assert_eq!(count(db, "tasks").await, 1);
        clean(db, &["tasks"]).await;

        let rollback = "INSERT INTO tasks (id) VALUES (3); ROLLBACK;";
        let error = apply(db, &[TABLE, ("rollback", rollback)]).await;
        assert!(error.unwrap_err().contains("ROLLBACK"));
        assert_eq!(count(db, "tasks").await, 0);
        // One that ends the transaction and does the rest well is finished.
        let whole = "INSERT INTO tasks (id) VALUES (3); COMMIT;";
        apply(db, &[TABLE, ("commit", whole)]).await.unwrap();
        assert_eq!(count(db, "zingy_migrations WHERE finished = 1").await, 2);
        clean(db, &["tasks"]).await;
    }

    /// Also the tables, where the database can.
    #[cfg(any(feature = "postgres", feature = "sqlserver"))]
    async fn undoes_a_failed_one(db: &Database) {
        let wrong = "CREATE TABLE half (id INT); INSERT INTO nowhere (id) VALUES (1);";
        for _ in 0..2 {
            let error = apply(db, &[("half", wrong)]).await.unwrap_err();
            assert!(error.contains("nowhere"), "{error}");
        }
        apply(db, &[("half", "CREATE TABLE half (id INT)")])
            .await
            .unwrap();
        clean(db, &["half"]).await;
    }

    #[cfg(feature = "mysql")]
    async fn says_what_mysql_left_half_done(db: &Database) {
        let wrong = "CREATE TABLE half (id INT); INSERT INTO nowhere (id) VALUES (1);";
        let error = apply(db, &[("half", wrong)]).await.unwrap_err();
        assert!(error.contains("Part of it was kept"), "{error}");
        // Neither repeated nor skipped, not even once corrected.
        let right = ("half", "CREATE TABLE half (id INT)");
        for list in [&[("half", wrong)][..], &[right], &[right, TABLE]] {
            let error = apply(db, list).await.unwrap_err();
            assert!(error.contains("half done"), "{error}");
        }
        run(db, "DROP TABLE half").await;
        run(db, "DELETE FROM zingy_migrations WHERE name = 'half'").await;
        apply(db, &[right]).await.unwrap();
        clean(db, &["half"]).await;
    }

    /// The files of `pg_dump` leave it empty.
    #[cfg(feature = "postgres")]
    async fn works_after_changing_the_path(db: &Database) {
        let dump = "SELECT pg_catalog.set_config('search_path', '', false);
                    CREATE TABLE public.tasks (id INT PRIMARY KEY);";
        apply(db, &[("dump", dump), ROWS]).await.unwrap();
        assert_eq!(count(db, "tasks").await, 2);
        clean(db, &["tasks"]).await;
    }

    #[cfg(feature = "postgres")]
    async fn respects_the_schema(db: &Database) {
        // Without the other databases, it is always this one.
        #[allow(irrefutable_let_patterns)]
        let Database::Postgres(pool) = db else {
            unreachable!()
        };
        run(db, "CREATE SCHEMA other").await;
        apply(db, &[TABLE]).await.unwrap();
        let options = (*pool.connect_options()).clone();
        let options = options.options([("search_path", "other,public")]);
        let other = sqlx::PgPool::connect_with(options).await.unwrap().into();
        // Another application, with its own tables and history.
        apply(&other, &[("first", TABLE.1), ROWS]).await.unwrap();
        assert_eq!(count(db, "other.tasks").await, 2);
        assert_eq!(count(db, "other.zingy_migrations").await, 2);
        assert_eq!(count(db, "public.zingy_migrations").await, 1);
        clean(db, &["other.tasks", "other.zingy_migrations", "tasks"]).await;
    }

    #[cfg(feature = "sqlserver")]
    async fn separates_batches(db: &Database) {
        // Each view has to be alone. The transaction it opens is never closed.
        let views = "SET NOCOUNT ON;\nGO\nCREATE VIEW one AS SELECT 1 AS n\nGO\n\
                     CREATE VIEW two AS SELECT 2 AS n\nGO\nBEGIN TRANSACTION;";
        apply(db, &[("views", views), TABLE]).await.unwrap();
        assert_eq!(count(db, "one").await + count(db, "two").await, 2);
        let wrong = "CREATE VIEW three AS SELECT 3 AS n\nGO\nSELECT * FROM nowhere";
        let wrong = apply(db, &[("views", views), TABLE, ("wrong", wrong)]).await;
        assert!(wrong.is_err());
        assert_eq!(count(db, "sys.views").await, 2);
        run(db, "DROP VIEW one; DROP VIEW two;").await;
        clean(db, &["tasks"]).await;
    }
}
