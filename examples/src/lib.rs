//! A list of tasks: the page, the form and the answers. It is the same for every database;
//! each one, in `src/bin/`, only says how to list, add and finish them.

use axum::{
    Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use zingy::{prelude::*, testing::TestApp};

/// The number of a task and its text.
pub type Task = (i32, String);

/// What the page needs from a database.
pub trait Tasks: Clone + Send + Sync + 'static {
    fn list(&self) -> impl Future<Output = Result<Vec<Task>, WebError>> + Send;
    fn add(&self, text: &str) -> impl Future<Output = Result<(), WebError>> + Send;
    fn finish(&self, id: i32) -> impl Future<Output = Result<(), WebError>> + Send;
}

/// Whoever visits only knows that something failed. The reason goes to the log.
pub fn failed(error: impl ToString) -> WebError {
    WebError::Internal(error.to_string())
}

pub async fn serve(tasks: impl Tasks) -> std::io::Result<()> {
    println!("Open http://localhost:3000");
    zingy::serve(routes(tasks), "127.0.0.1:3000").await
}

fn routes<T: Tasks>(tasks: T) -> Router {
    Router::new()
        .route("/", get(page::<T>).post(add::<T>))
        .route("/{id}", delete(finish::<T>))
        .with_state(tasks)
}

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
async fn view(tasks: &impl Tasks, error: Option<&str>) -> Result<Html, WebError> {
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

async fn page<T: Tasks>(State(tasks): State<T>) -> Result<Html, WebError> {
    Ok(Site::new("Tasks").page("Tasks", "/", view(&tasks, None).await?))
}

async fn add<T: Tasks>(
    State(tasks): State<T>,
    Form(input): Form<Input>,
) -> Result<Response, WebError> {
    let text = input.text.trim();
    if text.is_empty() || text.chars().count() > 100 {
        let error = Some("Write up to 100 characters.");
        let view = view(&tasks, error).await?;
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, view).into_response());
    }
    tasks.add(text).await?;
    Ok(view(&tasks, None).await?.into_response())
}

async fn finish<T: Tasks>(State(tasks): State<T>, Path(id): Path<i32>) -> Result<Html, WebError> {
    tasks.finish(id).await?;
    view(&tasks, None).await
}

/// What the test of each database does: use the page as a browser would.
pub async fn check(tasks: impl Tasks) {
    let app = TestApp::new(routes(tasks.clone()));
    let before = tasks.list().await.unwrap().len();
    let page = app.get("/").await;
    page.assert_status(200).assert_text("New task");
    let answer = app.post("/").form([("text", " ")]).hx().await;
    answer.assert_status(422);

    let text = "'; <b>Ñandú</b> 🦤 %";
    let answer = app.post("/").form([("text", text)]).hx().await;
    answer.assert_status(200).assert_text("<b>Ñandú</b> 🦤 %");
    let all = tasks.list().await.unwrap();
    let (id, saved) = all.last().unwrap();
    assert_eq!((all.len(), saved.as_str()), (before + 1, text));

    let answer = app.delete(&format!("/{id}")).hx().await;
    answer
        .assert_status(200)
        .assert_no_html(&format!("\"/{id}\""));
    assert_eq!(tasks.list().await.unwrap().len(), before);
}
