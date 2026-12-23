//! A list of tasks: the page, the form and the answers. It is the same for every database;
//! each one, in `src/bin/`, only says how to list, add and finish them.

use axum::{
    Form, Router,
    body::{Body, to_bytes},
    extract::{Path, State},
    http::{Request, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get},
};
use tower::ServiceExt;
use zingy::prelude::*;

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
    let send = async |method: &str, url: &str, body: &str| {
        let request = Request::builder()
            .method(method)
            .uri(url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body.to_owned()))
            .unwrap();
        let answer = routes(tasks.clone()).oneshot(request).await.unwrap();
        let status = answer.status();
        let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    };
    let before = tasks.list().await.unwrap().len();
    let (status, html) = send("GET", "/", "").await;
    assert!(status == StatusCode::OK && html.contains("New task"));
    let (status, _) = send("POST", "/", "text=+").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // '; <b>Ñandú</b> 🦤 %
    let text = "text=%27%3B+%3Cb%3E%C3%91and%C3%BA%3C%2Fb%3E+%F0%9F%A6%A4+%25";
    let (status, html) = send("POST", "/", text).await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.contains("&lt;b&gt;Ñandú&lt;/b&gt; 🦤 %"), "{html}");
    let all = tasks.list().await.unwrap();
    let (id, text) = all.last().unwrap();
    assert_eq!(
        (all.len(), text.as_str()),
        (before + 1, "'; <b>Ñandú</b> 🦤 %")
    );

    let (status, html) = send("DELETE", &format!("/{id}"), "").await;
    assert!(status == StatusCode::OK && !html.contains(&format!("\"/{id}\"")));
    assert_eq!(tasks.list().await.unwrap().len(), before);
}
