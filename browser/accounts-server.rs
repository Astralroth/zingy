//! The pages of `zingy::Accounts` for the browser tests, with its own database in PostgreSQL:
//! empty each time that it starts. They are in Spanish: the ones of the demo, which are alike, are
//! in English. It never sends an email, because its jobs don't start.

use axum::{Router, extract::State, routing::get};
use sqlx::{Connection, Executor, PgConnection, PgPool, postgres::PgConnectOptions};
use zingy::{Account, Accounts, Database, Jobs, Language, Mailer, mail::MailSettings, prelude::*};

const NAME: &str = "zingy_browser_accounts";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    zingy::set_language(Language::Spanish);
    let port = std::env::var("PORT")?;
    let mut server = PgConnectOptions::new_without_pgpass()
        .host("127.0.0.1")
        .username("postgres")
        .password(&std::env::var("TEST_PG_PASSWORD")?);
    if let Ok(port) = std::env::var("TEST_PG_PORT") {
        server = server.port(port.parse()?);
    }
    let mut connection = PgConnection::connect_with(&server).await?;
    let clean = format!("DROP DATABASE IF EXISTS {NAME} WITH (FORCE)");
    connection.execute(sqlx::AssertSqlSafe(clean)).await?;
    let create = format!("CREATE DATABASE {NAME}");
    connection.execute(sqlx::AssertSqlSafe(create)).await?;

    let db = Database::from(PgPool::connect_with(server.database(NAME)).await?);
    let settings = MailSettings::read(|name| match name {
        "SMTP_HOST" => Some("127.0.0.1".into()),
        "SMTP_FROM" => Some("tasks@example.com".into()),
        _ => None,
    })?;
    let mailer = Mailer::new(&settings.ok_or("it has a server")?)?;
    let jobs = Jobs::new(db.clone());
    jobs.prepare().await?;
    let site = Site::new("Tareas").link("Inicio", "/");
    let accounts =
        Accounts::new(db, site, format!("http://localhost:{port}")).emails(&jobs, mailer);
    accounts.prepare().await?;
    let link = accounts.setup_link().await?.ok_or("it is empty")?;

    let own = Router::new()
        .route("/", get(home))
        .route("/invite", get(invite));
    let routes = accounts.protect(own).merge(accounts.routes());
    let address = format!("127.0.0.1:{port}");
    let ready = address.clone();
    tokio::spawn(async move {
        // The tests start as soon as they read it.
        while tokio::net::TcpStream::connect(&ready).await.is_err() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        println!("Create the first account at {link}");
    });
    zingy::serve(routes.with_state(accounts), &address).await?;
    Ok(())
}

async fn home(State(accounts): State<Accounts>, me: Account) -> Html {
    // Some with texts of their own.
    let content = html! {
        p { "Hola, " (me.name) "." }
        (Rating::new("rating", "Opinión").error(Some("Elige una.")))
        (DateRange::new("from", "to", "Fechas").error(Some("Falta una.")))
        (SortableList::new("step", "Pasos").item(1, "Pedir").item(2, "Recibir"))
        (TransferList::new("member", "Equipo").option(1, "Ana", true).option(2, "Eva", false))
        (Autocomplete::new("person", "Persona", "/people"))
        (Pagination::new(2, 3, "#pages", |page| format!("/?page={page}")))
    };
    accounts.site(&me).page("Inicio", "/", content)
}

/// The link that someone new would receive.
async fn invite(State(accounts): State<Accounts>) -> Result<Html, WebError> {
    let person = accounts
        .create("Eva", "eva@example.com", "editor")
        .await?
        .ok_or(WebError::NotFound)?;
    let link = accounts.password_link(person.id).await?;
    Ok(html! { (maud::DOCTYPE) (link) })
}
