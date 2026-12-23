//! The tasks in MySQL, through `sqlx`:
//!
//! `DATABASE_URL=mysql://user:password@127.0.0.1/tasks cargo run -p examples --bin mysql`

use examples::{Task, Tasks, failed};
use sqlx::MySqlPool;
use zingy::WebError;

#[derive(Clone)]
struct MySql(MySqlPool);

impl Tasks for MySql {
    async fn list(&self) -> Result<Vec<Task>, WebError> {
        sqlx::query_as("SELECT id, text FROM tasks ORDER BY id")
            .fetch_all(&self.0)
            .await
            .map_err(failed)
    }

    async fn add(&self, text: &str) -> Result<(), WebError> {
        let sql = "INSERT INTO tasks (text) VALUES (?)";
        let result = sqlx::query(sql).bind(text).execute(&self.0).await;
        result.map(drop).map_err(failed)
    }

    async fn finish(&self, id: i32) -> Result<(), WebError> {
        let sql = "DELETE FROM tasks WHERE id = ?";
        let result = sqlx::query(sql).bind(id).execute(&self.0).await;
        result.map(drop).map_err(failed)
    }
}

async fn connect() -> Result<MySql, Box<dyn std::error::Error>> {
    let pool = MySqlPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let sql = "CREATE TABLE IF NOT EXISTS tasks (
                   id   INT AUTO_INCREMENT PRIMARY KEY,
                   text VARCHAR(100) NOT NULL
               )";
    sqlx::query(sql).execute(&pool).await?;
    Ok(MySql(pool))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    Ok(examples::serve(connect().await?).await?)
}

#[tokio::test]
#[ignore = "needs MySQL"]
async fn works() {
    examples::check(connect().await.unwrap()).await;
}
