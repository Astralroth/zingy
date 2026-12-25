//! A list of tasks made with Zingy: https://astralroth.github.io/zingy/docs
//!
//! The page and its answers are here, and the queries in `tasks.rs`. Everybody shares the tasks.

mod tasks;

use axum::{
    Form, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use tasks::Tasks;
use tracing::Level;
use tracing_subscriber::{filter::Targets, prelude::*};
use zingy::prelude::*;

#[derive(serde::Deserialize)]
struct Input {
    #[serde(default)]
    text: String,
}

fn form(error: Option<&str>) -> Html {
    let field = Field::new("text", "New task").max_length(100).error(error);
    let add = Hx::post("/").target("#tasks").swap("outerHTML");
    HxForm::new(add, field.to_html())
        .save_text("Add")
        .without_cancel()
        .to_html()
}

/// What changes: each answer replaces it.
async fn view(tasks: &Tasks, error: Option<&str>) -> Result<Html, WebError> {
    let mut table = Table::new(["Task", ""]).empty_text("Nothing to do.");
    for (id, text) in tasks.list().await? {
        let done = Hx::delete(format!("/{id}"))
            .target("#tasks")
            .swap("outerHTML");
        let button = Button::new("Done").label(format!("Done: {text}")).hx(done);
        table = table.row([html! { (text) }, html! { div.row { (button) } }]);
    }
    Ok(html! { div id="tasks" { (Card::new(form(error))) (table) } })
}

async fn page(State(tasks): State<Tasks>) -> Result<Html, WebError> {
    let site = Site::new("Tasks").stylesheet("/theme.css");
    Ok(site.page("Tasks", "/", view(&tasks, None).await?))
}

async fn add(State(tasks): State<Tasks>, Form(input): Form<Input>) -> Result<Response, WebError> {
    let text = input.text.trim();
    if text.is_empty() || text.chars().count() > 100 {
        let error = Some("Write up to 100 characters.");
        let view = view(&tasks, error).await?;
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, view).into_response());
    }
    tasks.add(text).await?;
    Ok(view(&tasks, None).await?.into_response())
}

async fn finish(State(tasks): State<Tasks>, Path(id): Path<i32>) -> Result<Html, WebError> {
    tasks.finish(id).await?;
    view(&tasks, None).await
}

/// Your colors, typeface and spacing.
async fn theme() -> impl IntoResponse {
    let css = [(header::CONTENT_TYPE, "text/css; charset=utf-8")];
    (css, include_str!("theme.css"))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // What is already set in the terminal goes before the file.
    if let Err(error) = dotenvy::dotenv()
        && !error.not_found()
    {
        return Err(format!("the file .env has a mistake: {error}").into());
    }
    // Visitors only see that something failed. The reason goes to this log. From the libraries,
    // only their warnings: some write each query.
    let own = env!("CARGO_CRATE_NAME");
    let levels = Targets::new()
        .with_default(Level::WARN)
        .with_targets([(own, Level::INFO), ("zingy", Level::INFO)]);
    tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(levels)
        .init();
    let tasks = Tasks::connect()
        .await
        .map_err(|error| format!("the database doesn't answer, check the file .env: {error}"))?;
    let routes = Router::new()
        .route("/", get(page).post(add))
        .route("/{id}", delete(finish))
        .route("/theme.css", get(theme))
        .with_state(tasks);
    println!("Open http://localhost:3000");
    zingy::serve(routes, "127.0.0.1:3000").await?;
    Ok(())
}
