//! Several copies of the same application, in PostgreSQL: what someone changes in one reaches the
//! pages open in the others, and the attempts to sign in are counted together.
//!
//! ```sh
//! export DATABASE_URL=postgres://user:password@127.0.0.1/tasks
//! PORT=3001 cargo run -p examples --bin copies
//! PORT=3002 cargo run -p examples --bin copies
//! ```
//!
//! In front goes a proxy that shares the requests out between both, such as Caddy with this
//! `Caddyfile`. While one of them is closed, the last line lets it look for the other:
//!
//! ```text
//! http://localhost:3000 {
//!     reverse_proxy 127.0.0.1:3001 127.0.0.1:3002 {
//!         lb_policy round_robin
//!         lb_try_duration 5s
//!     }
//! }
//! ```
//!
//! Open <http://localhost:3000> in two browsers. To create the first account, use the last link
//! that they write: each copy replaces the one before.

use axum::{
    Form, Router,
    extract::State,
    response::{IntoResponse, Response},
    routing::get,
};
use sqlx::PgPool;
use zingy::{Account, Accounts, Database, Live, prelude::*};

/// All the copies apply them, one after another. The new ones have to work with the version of the
/// application that is still running in the others.
const MIGRATIONS: &[(&str, &str)] = &[(
    "001_notes",
    "CREATE TABLE notes (
        id   INT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
        text VARCHAR(100) NOT NULL
    )",
)];

const CHANGED: &str = "notes-changed";

#[derive(Clone)]
struct App {
    pool: PgPool,
    accounts: Accounts,
    live: Live,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = PgPool::connect(&std::env::var("DATABASE_URL")?).await?;
    let app = prepare(pool).await?;
    if let Some(link) = app.accounts.setup_link().await? {
        println!("Create the first account at {link}");
    }
    let port = std::env::var("PORT").unwrap_or_else(|_| "3001".into());
    let live = app.live.clone();
    zingy::serve(routes(app), &format!("127.0.0.1:{port}")).await?;
    live.finish().await;
    Ok(())
}

async fn prepare(pool: PgPool) -> Result<App, WebError> {
    let db = Database::from(pool.clone());
    // The address of the proxy, and not the one of this copy.
    let address = std::env::var("PUBLIC_URL").unwrap_or_else(|_| "http://localhost:3000".into());
    let site = Site::new("Notes").link("Notes", "/").live("/live");
    let accounts = Accounts::new(db.clone(), site, address).share_limits();
    accounts.prepare().await?;
    let live = Live::shared(db.clone());
    live.prepare().await?;
    zingy::Migrations::new(MIGRATIONS).run(&db).await?;
    Ok(App {
        pool,
        accounts,
        live,
    })
}

fn routes(app: App) -> Router {
    let own = Router::new()
        .route("/", get(page).post(add))
        .route("/notes", get(notes))
        .route(
            "/live",
            get(async |State(app): State<App>| app.live.listen()),
        );
    let routes = app.accounts.protect(own).merge(app.accounts.routes());
    app.live.clone().announcing(routes.with_state(app))
}

async fn notes(State(app): State<App>) -> Result<Html, WebError> {
    let notes: Vec<(String,)> = sqlx::query_as("SELECT text FROM notes ORDER BY id")
        .fetch_all(&app.pool)
        .await
        .map_err(examples::failed)?;
    Ok(html! { ul { @for (text,) in notes { li { (text) } } } })
}

async fn page(State(app): State<App>, me: Account) -> Result<Html, WebError> {
    let content = html! {
        (Card::new(form(&Fields::new(fields))))
        div #notes hx-get="/notes" hx-trigger={ (CHANGED) " from:body" } { (notes(State(app.clone())).await?) }
    };
    Ok(app.accounts.site(&me).page("Notes", "/", content))
}

fn fields(f: &mut Fields) -> String {
    f.add(
        Field::new("text", "New note").required().max_length(100),
        "",
    )
}

fn form(fields: &Fields) -> Html {
    let hx = Hx::post("/").target("this").swap("outerHTML");
    HxForm::new(hx, fields.to_html())
        .save_text("Add")
        .without_cancel()
        .to_html()
}

async fn add(
    State(app): State<App>,
    Form(sent): Form<Vec<(String, String)>>,
) -> Result<Response, WebError> {
    let text = match Fields::read(sent, fields) {
        Ok((text, _)) => text,
        Err(fields) => return Ok((fields.status(), form(&fields)).into_response()),
    };
    sqlx::query("INSERT INTO notes (text) VALUES ($1)")
        .bind(text)
        .execute(&app.pool)
        .await
        .map_err(examples::failed)?;
    // In this page and, through the database, in the ones of every copy.
    Ok((Actions::new().event(CHANGED), form(&Fields::new(fields))).into_response())
}

#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn works() {
    use zingy::testing::TestApp;
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = PgPool::connect(&url).await.unwrap();
    // Two copies at once, as when the computer starts.
    let (one, two) = tokio::join!(prepare(pool.clone()), prepare(pool));
    let (one, two) = (one.unwrap(), two.unwrap());
    let email = format!("notes-{}@example.com", std::process::id());
    let ana = one.accounts.create("Ana", &email, "admin").await.unwrap();
    let cookie = one.accounts.start_session(&ana.unwrap()).await.unwrap();
    let [one, two] = [one, two].map(|app| TestApp::new(routes(app)));
    for app in [&one, &two] {
        app.get("/").await.assert_redirect("/login");
        app.set_cookie(cookie.clone());
    }
    let added = one.post("/").hx().form([("text", "Buy Ñandú")]).await;
    added.assert_status(200);
    assert!(added.header("zingy-announced").is_some());
    two.get("/notes").await.assert_text("Buy Ñandú");
}
