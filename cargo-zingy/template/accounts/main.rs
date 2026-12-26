//! A list of tasks made with Zingy: https://astralroth.github.io/zingy/docs
//!
//! The page and its answers are here, the queries in `tasks.rs`, and who can sign in, in
//! `people.rs`. Everybody who has signed in shares the tasks.

mod people;
mod tasks;

use axum::{
    Form, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use tasks::Tasks;
use tracing::Level;
use tracing_subscriber::{filter::Targets, prelude::*};
use zingy::{Account, Accounts, Database, Jobs, Mailer, mail::MailSettings, prelude::*};

/// What the pages use.
#[derive(Clone)]
pub struct App {
    pub accounts: Accounts,
    pub tasks: Tasks,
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

async fn page(State(app): State<App>, me: Account) -> Result<Html, WebError> {
    let content = view(&app.tasks, None).await?;
    Ok(app.accounts.site(&me).page("Tasks", "/", content))
}

async fn add(State(app): State<App>, Form(input): Form<Input>) -> Result<Response, WebError> {
    let text = input.text.trim();
    if text.is_empty() || text.chars().count() > 100 {
        let error = Some("Write up to 100 characters.");
        let view = view(&app.tasks, error).await?;
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, view).into_response());
    }
    app.tasks.add(text).await?;
    Ok(view(&app.tasks, None).await?.into_response())
}

async fn finish(State(app): State<App>, Path(id): Path<i32>) -> Result<Html, WebError> {
    app.tasks.finish(id).await?;
    view(&app.tasks, None).await
}

/// Your colors, typeface and spacing.
async fn theme() -> impl IntoResponse {
    let css = [(header::CONTENT_TYPE, "text/css; charset=utf-8")];
    (css, include_str!("theme.css"))
}

fn accounts(db: Database) -> Accounts {
    let site = Site::new("Tasks")
        .stylesheet("/theme.css")
        .link("Tasks", "/");
    // For the links to choose a password.
    let address = std::env::var("ADDRESS").unwrap_or_else(|_| "http://localhost:3000".into());
    Accounts::new(db, site, address).adapt(|site, me| match me.role.as_str() {
        "admin" => site.link("People", "/people"),
        _ => site,
    })
}

fn routes(app: App) -> Router {
    let people = Router::new()
        .route("/people", get(people::page).post(people::add))
        .route("/people/{id}/link", post(people::link))
        .route("/people/{id}/active/{active}", post(people::set_active));
    let own = Router::new()
        .route("/", get(page).post(add))
        .route("/{id}", delete(finish))
        .merge(app.accounts.only(["admin"], people));
    // What is added after `protect` can be opened without signing in.
    app.accounts
        .protect(own)
        .merge(app.accounts.routes())
        // Also for the page to sign in.
        .route("/theme.css", get(theme))
        .with_state(app)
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
    let db = Database::from(tasks.0.clone());
    let mut accounts = accounts(db.clone());
    accounts.prepare().await?;
    // Work in the background. The emails wait there until they are sent.
    let jobs = Jobs::new(db);
    jobs.prepare().await?;
    if let Some(settings) = MailSettings::from_env()? {
        accounts = accounts.emails(&jobs, Mailer::new(&settings)?);
    }
    match accounts.setup_link().await? {
        Some(link) => println!("Create the first account at {link}"),
        None => println!("Open http://localhost:3000"),
    }
    let running = jobs.start();
    let served = zingy::serve(routes(App { accounts, tasks }), "127.0.0.1:3000").await;
    // The ones being done finish, and the others wait in the database.
    running.stop().await;
    Ok(served?)
}
