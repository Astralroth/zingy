//! The tasks, in PostgreSQL.

use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;
use zingy::WebError;

#[derive(Clone)]
pub struct Tasks(pub PgPool);

impl Tasks {
    /// Opens the database of `DATABASE_URL`, and creates the table if it isn't there.
    pub async fn connect() -> Result<Self, Box<dyn std::error::Error>> {
        let url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL is missing")?;
        let options = PgPoolOptions::new().acquire_timeout(Duration::from_secs(5));
        let pool = options.connect(&url).await?;
        let sql = "CREATE TABLE IF NOT EXISTS tasks (
                       id   INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
                       text VARCHAR(100) NOT NULL
                   )";
        sqlx::query(sql).execute(&pool).await?;
        Ok(Self(pool))
    }

    /// The number of each task and its text.
    pub async fn list(&self) -> Result<Vec<(i32, String)>, WebError> {
        sqlx::query_as("SELECT id, text FROM tasks ORDER BY id")
            .fetch_all(&self.0)
            .await
            .map_err(failed)
    }

    pub async fn add(&self, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO tasks (text) VALUES ($1)";
        let result = sqlx::query(sql).bind(text).execute(&self.0).await;
        result.map(drop).map_err(failed)
    }

    pub async fn finish(&self, id: i32) -> Result<(), WebError> {
        let sql = "DELETE FROM tasks WHERE id = $1";
        let result = sqlx::query(sql).bind(id).execute(&self.0).await;
        result.map(drop).map_err(failed)
    }
}

fn failed(error: sqlx::Error) -> WebError {
    WebError::Internal(error.to_string())
}
