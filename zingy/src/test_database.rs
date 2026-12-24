//! A new database for a test that needs a real one, deleted afterwards. The servers and their
//! variables are the ones of the tests of the demo:
//!
//! - SQL Server: `TEST_DB_HOST` (LocalDB without it), as `sa` with `TEST_DB_PASSWORD`, or with
//!   the Windows account without it.
//! - PostgreSQL on this computer: `TEST_PG_PASSWORD` and `TEST_PG_PORT`, as `postgres`.
//! - MySQL on this computer: `TEST_MYSQL_PASSWORD` and `TEST_MYSQL_PORT`, as `root`.
//!
//! ```ignore
//! #[tokio::test]
//! #[ignore = "needs PostgreSQL"]
//! async fn postgres() {
//!     test_database::postgres("accounts", passes_everything).await;
//! }
//!
//! async fn passes_everything(db: Database) { … }
//! ```

use crate::Database;

fn name_of(test: &str) -> String {
    format!("zingy_test_{test}_{}", std::process::id())
}

/// As a separate task, a failed check still lets the database be deleted.
async fn check<F>(checks: F) -> Result<(), tokio::task::JoinError>
where
    F: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(checks).await
}

#[cfg(any(feature = "postgres", feature = "mysql"))]
fn port(variable: &str, usual: u16) -> u16 {
    std::env::var(variable).map_or(usual, |port| port.parse().unwrap())
}

/// Gives the checks an empty database of PostgreSQL.
#[cfg(feature = "postgres")]
pub(crate) async fn postgres<F>(test: &str, checks: impl FnOnce(Database) -> F)
where
    F: Future<Output = ()> + Send + 'static,
{
    use sqlx::postgres::{PgConnectOptions, PgPool};
    let name = name_of(test);
    let server = PgConnectOptions::new_without_pgpass()
        .host("127.0.0.1")
        .port(port("TEST_PG_PORT", 5432))
        .username("postgres")
        .password(&std::env::var("TEST_PG_PASSWORD").expect("TEST_PG_PASSWORD"))
        .database("postgres");
    let admin = PgPool::connect_with(server.clone()).await.unwrap();
    let admin = Database::from(admin);
    run(&admin, &format!("CREATE DATABASE {name}")).await;
    let pool = PgPool::connect_with(server.database(&name)).await.unwrap();
    let result = check(checks(pool.into())).await;
    run(&admin, &format!("DROP DATABASE {name} WITH (FORCE)")).await;
    result.unwrap();
}

/// Gives the checks an empty database of MySQL.
#[cfg(feature = "mysql")]
pub(crate) async fn mysql<F>(test: &str, checks: impl FnOnce(Database) -> F)
where
    F: Future<Output = ()> + Send + 'static,
{
    use sqlx::mysql::{MySqlConnectOptions, MySqlPool};
    let name = name_of(test);
    let server = MySqlConnectOptions::new()
        .host("127.0.0.1")
        .port(port("TEST_MYSQL_PORT", 3306))
        .username("root")
        .password(&std::env::var("TEST_MYSQL_PASSWORD").expect("TEST_MYSQL_PASSWORD"));
    let admin = MySqlPool::connect_with(server.clone()).await.unwrap();
    let admin = Database::from(admin);
    run(&admin, &format!("CREATE DATABASE {name}")).await;
    let pool = MySqlPool::connect_with(server.database(&name))
        .await
        .unwrap();
    let result = check(checks(pool.into())).await;
    run(&admin, &format!("DROP DATABASE {name}")).await;
    result.unwrap();
}

/// Gives the checks an empty database of SQL Server.
#[cfg(feature = "sqlserver")]
pub(crate) async fn sql_server<F>(test: &str, checks: impl FnOnce(Database) -> F)
where
    F: Future<Output = ()> + Send + 'static,
{
    let name = name_of(test);
    let pool = |database: &str| {
        let pool = mssql_rs::TdsManager::create_pool(sql_server_config(database), 10);
        Database::from(pool.unwrap())
    };
    let admin = pool("master");
    run(&admin, &format!("CREATE DATABASE {name}")).await;
    let result = check(checks(pool(&name))).await;
    let sql = format!(
        "ALTER DATABASE {name} SET SINGLE_USER WITH ROLLBACK IMMEDIATE; DROP DATABASE {name};"
    );
    run(&admin, &sql).await;
    result.unwrap();
}

#[cfg(feature = "sqlserver")]
fn sql_server_config(database: &str) -> mssql_rs::Config {
    use mssql_rs::{AuthMethod, EncryptionLevel};
    let host =
        std::env::var("TEST_DB_HOST").unwrap_or_else(|_| r"(localdb)\MSSQLLocalDB".to_owned());
    let mut config = mssql_rs::Config::new();
    config.database(database).trust_cert();
    if let Ok(password) = std::env::var("TEST_DB_PASSWORD") {
        // In a container, for example.
        config
            .authentication(AuthMethod::sql_server("sa", password))
            .encryption(EncryptionLevel::Required)
            .host(host)
            .port(1433);
        return config;
    }
    // The connection never leaves this computer.
    config
        .authentication(AuthMethod::integrated())
        .encryption(EncryptionLevel::Off);
    if let Some(instance) = host.strip_prefix(r"(localdb)\") {
        config.named_pipe(Some(localdb_pipe(instance)));
    } else {
        config.host(".").shared_memory();
        if let Some((_, instance)) = host.split_once('\\') {
            config.instance_name(instance);
        }
    }
    config
}

/// Starts a LocalDB instance and returns its pipe, which changes every time.
#[cfg(feature = "sqlserver")]
fn localdb_pipe(instance: &str) -> String {
    let run = |action| {
        std::process::Command::new("sqllocaldb")
            .args([action, instance])
            .output()
            .unwrap()
    };
    run("start");
    let info = String::from_utf8_lossy(&run("info").stdout).into_owned();
    let pipe = info
        .split_whitespace()
        .find_map(|word| word.strip_prefix("np:"));
    pipe.expect("LocalDB did not start").to_owned()
}

/// Runs one or more statements, only to prepare or check something in a test.
pub(crate) async fn run(db: &Database, sql: &str) {
    match db {
        #[cfg(feature = "postgres")]
        Database::Postgres(pool) => {
            let sql = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
            sql.execute(pool).await.map(drop).unwrap();
        }
        #[cfg(feature = "mysql")]
        Database::MySql(pool) => {
            let sql = sqlx::raw_sql(sqlx::AssertSqlSafe(sql));
            sql.execute(pool).await.map(drop).unwrap();
        }
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(pool) => {
            let mut client = pool.get().await.unwrap();
            Box::pin(client.execute(sql, &[])).await.unwrap();
        }
    }
}

/// How many rows a table has. After its name there can be a `WHERE`.
pub(crate) async fn count(db: &Database, table: &str) -> i64 {
    let lock = match db {
        // Without locking the table, it can miss a row that is changing at that moment.
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(_) => "WITH (TABLOCK)",
        #[allow(unreachable_patterns)] // With only SQL Server.
        _ => "",
    };
    let (table, rest) = table.split_once(' ').unwrap_or((table, ""));
    let sql = format!("SELECT COUNT(*) AS total FROM {table} {lock} {rest}");
    match db {
        #[cfg(feature = "postgres")]
        Database::Postgres(pool) => {
            let sql = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
            sql.fetch_one(pool).await.unwrap()
        }
        #[cfg(feature = "mysql")]
        Database::MySql(pool) => {
            let sql = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
            sql.fetch_one(pool).await.unwrap()
        }
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(pool) => {
            let mut client = pool.get().await.unwrap();
            let rows = Box::pin(client.query(sql, &[])).await.unwrap();
            let total: i32 = rows.into_first_result()[0].get("total").unwrap();
            total.into()
        }
    }
}
