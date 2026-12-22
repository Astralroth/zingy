mod account;
mod customers;
mod data;
#[cfg(test)]
mod tests;
mod users;

use axum::{
    Extension, Router, extract::State, http::StatusCode, middleware, response::Redirect,
    routing::get,
};
use data::{Database, Role, Settings, User};
use std::sync::Arc;
use tracing::level_filters::LevelFilter;
use tracing_subscriber::{filter::Targets, prelude::*};
use zingy::{auth, prelude::*};

#[derive(Clone)]
struct AppState {
    db: Database,
    limits: account::Limits,
    /// Allows creating the first account. `None` if there was one on startup.
    setup_token: Option<Arc<str>>,
    /// Address people use to open the application, for the links sent to them.
    public_url: Arc<str>,
}

impl AppState {
    /// Menu and sign-out button for whoever has signed in.
    fn site(&self, user: &User) -> Site {
        let mut site = Site::new("Zingy")
            .link("Customers", "/customers")
            .link("Components", "/components");
        if user.role == Role::Admin {
            site = site.link("Users", "/users");
        }
        site.account(html! {
            a href="/account" { (user.name) }
            (Button::new("Sign out").hx(Hx::post("/logout")))
        })
    }
}

impl AppState {
    fn new(db: Database, public_url: &str) -> Self {
        Self {
            db,
            limits: account::Limits::new(),
            setup_token: None,
            public_url: public_url.trim_end_matches('/').into(),
        }
    }
}

fn routes(state: AppState) -> Router {
    let login = middleware::from_fn_with_state(state.clone(), account::require_login);
    Router::new()
        .route("/", get(async || Redirect::to("/customers")))
        .route("/components", get(components))
        .merge(account::routes())
        .merge(account::only(Role::Admin, users::routes()))
        .merge(customers::routes())
        // Only the routes above this line require signing in.
        .route_layer(login)
        .merge(account::public_routes())
        .route("/health", get(health))
        .with_state(state)
}

/// The libraries only log errors: the database driver is very detailed.
fn start_log() {
    let ours = Targets::new()
        .with_default(LevelFilter::ERROR)
        .with_targets([("zingy", LevelFilter::INFO), ("demo", LevelFilter::INFO)]);
    let output = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_writer(std::io::stderr);
    tracing_subscriber::registry()
        .with(output)
        .with(ours)
        .init();
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    start_log();
    // The file is optional, but one with mistakes must not be ignored.
    if let Err(error) = dotenvy::dotenv()
        && !error.not_found()
    {
        return Err(format!("can't read .env: {error}").into());
    }
    let db = match Settings::from_env()? {
        Some(settings) => {
            tracing::info!(
                "Using SQL Server: {} on {}",
                settings.database,
                settings.host
            );
            Database::connect(&settings).await?
        }
        None => {
            tracing::info!("Using sample data in memory. Set DB_HOST to use SQL Server.");
            Database::in_memory()
        }
    };
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let public_url =
        std::env::var("PUBLIC_URL").unwrap_or_else(|_| format!("http://localhost:{port}"));
    let mut state = AppState::new(db, &public_url);

    // For whoever manages the server, if no administrator can sign in.
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => {}
        ["reset-password", email] => {
            let (user, _) = state
                .db
                .find_login(email)
                .await?
                .ok_or("no user has that email")?;
            println!("{}", account::password_link(&state, user.id).await?);
            return Ok(());
        }
        _ => return Err("usage: demo [reset-password EMAIL]".into()),
    }

    if !state.db.has_users().await? {
        let token = auth::random_token()?;
        println!(
            "Create the first account at {}/setup?token={token}",
            state.public_url
        );
        state.setup_token = Some(token.into());
    }
    zingy::serve(routes(state), &format!("{host}:{port}")).await?;
    Ok(())
}

/// For whatever watches the application: fails if the database doesn't respond.
async fn health(State(state): State<AppState>) -> (StatusCode, &'static str) {
    match state.db.ping().await {
        Ok(()) => (StatusCode::OK, "ok"),
        Err(error) => {
            tracing::error!("health check: {error}");
            (StatusCode::SERVICE_UNAVAILABLE, "database unavailable")
        }
    }
}

/// Showcase of every component.
async fn components(State(state): State<AppState>, Extension(user): Extension<User>) -> Html {
    let tones = [
        ("Neutral", Tone::Neutral),
        ("Primary", Tone::Primary),
        ("Success", Tone::Success),
        ("Warning", Tone::Warning),
        ("Danger", Tone::Danger),
    ];
    state.site(&user).page("Components", "/components", html! {
        (Card::new(html! {
            div.row {
                @for (text, tone) in tones { (Button::new(text).tone(tone)) }
                (Button::new("Disabled").disabled(true))
            }
        }).title("Buttons"))
        (Card::new(html! {
            div.row { @for (text, tone) in tones { (Badge::new(text, tone)) } }
        }).title("Badges"))
        (Card::new(html! {
            (Alert::new("Your changes were saved.", Tone::Success))
            (Alert::new("Your session expires in 5 minutes.", Tone::Warning))
        }).title("Alerts"))
        (Card::new(html! {
            (Field::new("example", "Field with an error").value("abc").error(Some("Enter a number.")))
            (Select::new("region", "Region").option("rm", "Metropolitana").option("an", "Antofagasta").value("an"))
            (TextArea::new("notes", "Notes").value("Text on\nseveral lines"))
            (Checkbox::new("news", "Receive news").checked(true))
        }).title("Fields"))
        (Card::new(Tabs::new("info")
            .panel("Summary", html! { p { "Summary content." } })
            .panel("History", html! { p { "History content." } })
            .to_html()).title("Tabs"))
    })
}
