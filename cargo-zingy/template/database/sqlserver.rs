//! The tasks, in SQL Server.

use mssql_rs::{AuthMethod, Config, EncryptionLevel, Pool, Row, TdsManager};
use zingy::WebError;

#[derive(Clone)]
pub struct Tasks(pub Pool);

impl Tasks {
    /// Opens the database that `.env` says, and creates the table if it isn't there.
    pub async fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let var = |name: &str| std::env::var(name).map_err(|_| format!("{name} is missing"));
        let mut config = Config::new();
        config.database(var("DB_NAME")?);
        if let Ok(user) = var("DB_USER") {
            config
                .host(var("DB_HOST")?)
                .port(1433)
                .authentication(AuthMethod::sql_server(user, var("DB_PASSWORD")?))
                .encryption(EncryptionLevel::Required);
            // Only for tests: it accepts a certificate that can't be verified.
            if var("DB_TRUST_CERT").is_ok_and(|yes| yes == "true") {
                config.trust_cert();
            }
        } else {
            // With the Windows account, by shared memory: it never leaves this computer.
            config
                .host(".")
                .instance_name(var("DB_HOST")?)
                .shared_memory()
                .authentication(AuthMethod::integrated())
                .encryption(EncryptionLevel::Off)
                .trust_cert();
        }
        let pool = Pool::builder(TdsManager::new(config)).build()?;
        let sql = "IF OBJECT_ID('tasks') IS NULL
                       CREATE TABLE tasks (
                           id   INT IDENTITY PRIMARY KEY,
                           -- 100 characters: some, such as emoji, take two units.
                           text NVARCHAR(200) NOT NULL
                       )";
        pool.get().await?.execute(sql, &[]).await?;
        Ok(Self(pool))
    }

    /// The number of each task and its text.
    pub async fn list(&self) -> Result<Vec<(i32, String)>, WebError> {
        let mut client = self.0.get().await.map_err(failed)?;
        let sql = "SELECT id, text FROM tasks ORDER BY id";
        let result = client.query(sql, &[]).await.map_err(failed)?;
        let rows = result.into_first_result();
        let task = |row: &Row| {
            let id = row.try_get("id").map_err(failed)?;
            let text = row.try_get("text").map_err(failed)?;
            id.zip(text).ok_or_else(|| failed("they can't be NULL"))
        };
        rows.iter().map(task).collect()
    }

    pub async fn add(&self, text: &str) -> Result<(), WebError> {
        let mut client = self.0.get().await.map_err(failed)?;
        let sql = "INSERT INTO tasks (text) VALUES (@P1)";
        client.execute(sql, &[&text]).await.map_err(failed)?;
        Ok(())
    }

    pub async fn finish(&self, id: i32) -> Result<(), WebError> {
        let mut client = self.0.get().await.map_err(failed)?;
        let sql = "DELETE FROM tasks WHERE id = @P1";
        client.execute(sql, &[&id]).await.map_err(failed)?;
        Ok(())
    }
}

fn failed(error: impl ToString) -> WebError {
    WebError::Internal(error.to_string())
}
