//! The smallest application with a list that changes: `cargo run -p zingy --example tasks`.
//!
//! There is no database: the tasks are gone when it closes. Everybody shares them, without
//! signing in: the demo has an example of both things.

use axum::{
    Form, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use std::sync::{Arc, Mutex};
use zingy::prelude::*;

#[derive(Default)]
struct Data {
    last_id: u32,
    tasks: Vec<(u32, String)>,
}

type Tasks = Arc<Mutex<Data>>;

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
fn view(tasks: &Tasks, error: Option<&str>) -> Html {
    let data = tasks.lock().unwrap();
    let mut table = Table::new(["Task", ""]).empty_text("Nothing to do.");
    for (id, text) in &data.tasks {
        let done = Hx::delete(format!("/{id}"))
            .target("#tasks")
            .swap("outerHTML");
        let button = Button::new("Done").label(format!("Done: {text}")).hx(done);
        table = table.row([html! { (text) }, html! { div.row { (button) } }]);
    }
    html! { div id="tasks" { (Card::new(form(error))) (table) } }
}

async fn page(State(tasks): State<Tasks>) -> Html {
    Site::new("Tasks")
        .stylesheet("/theme.css")
        .page("Tasks", "/", view(&tasks, None))
}

async fn add(State(tasks): State<Tasks>, Form(input): Form<Input>) -> Response {
    let text = input.text.trim();
    if text.is_empty() || text.chars().count() > 100 {
        let error = Some("Write up to 100 characters.");
        return (StatusCode::UNPROCESSABLE_ENTITY, view(&tasks, error)).into_response();
    }
    let mut data = tasks.lock().unwrap();
    data.last_id += 1;
    let id = data.last_id;
    data.tasks.push((id, text.into()));
    drop(data);
    view(&tasks, None).into_response()
}

async fn finish(State(tasks): State<Tasks>, Path(id): Path<u32>) -> Html {
    tasks
        .lock()
        .unwrap()
        .tasks
        .retain(|(other, _)| *other != id);
    view(&tasks, None)
}

/// Your colors, typeface and spacing.
async fn theme() -> impl IntoResponse {
    let css = [(header::CONTENT_TYPE, "text/css; charset=utf-8")];
    (css, include_str!("theme.css"))
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let routes = Router::new()
        .route("/", get(page).post(add))
        .route("/{id}", delete(finish))
        .route("/theme.css", get(theme))
        .with_state(Tasks::default());
    println!("Open http://localhost:3000");
    zingy::serve(routes, "127.0.0.1:3000").await
}
