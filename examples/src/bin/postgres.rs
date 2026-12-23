//! The tasks in PostgreSQL, through `sqlx`:
//!
//! `DATABASE_URL=postgres://user:password@127.0.0.1/tasks cargo run -p examples --bin postgres`

use examples::{Task, Tasks, failed};
use sqlx::PgPool;
use zingy::WebError;

#[derive(Clone)]
struct Postgres(PgPool);

impl Tasks for Postgres {
    async fn list(&self) -> Result<Vec<Task>, WebError> {
        sqlx::query_as("SELECT id, text FROM tasks ORDER BY id")
            .fetch_all(&self.0)
            .await
            .map_err(failed)
    }

    async fn add(&self, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO tasks (text) VALUES ($1)";
        let result = sqlx::query(sql).bind(text).execute(&self.0).await;
        result.map(drop).map_err(failed)
    }

    async fn finish(&self, id: i32) -> Result<(), WebError> {
        let sql = "DELETE FROM tasks WHERE id = $1";
        let result = sqlx::query(sql).bind(id).execute(&self.0).await;
        result.map(drop).map_err(failed)
    }
}

async fn connect() -> Result<Postgres, Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let sql = "CREATE TABLE IF NOT EXISTS tasks (
                   id   INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
                   text VARCHAR(100) NOT NULL
               )";
    sqlx::query(sql).execute(&pool).await?;
    Ok(Postgres(pool))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    Ok(examples::serve(connect().await?).await?)
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn works() {
    examples::check(connect().await.unwrap()).await;
}
