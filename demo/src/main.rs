mod account;
mod customers;
mod data;
#[cfg(test)]
mod tests;

use axum::{
    Extension, Router,
    extract::State,
    middleware,
    response::Redirect,
    routing::{get, post},
};
use data::{Database, Settings, User};
use std::{sync::Arc, time::Duration};
use zingy::{auth, prelude::*};

#[derive(Clone)]
struct AppState {
    db: Database,
    attempts: auth::Attempts,
    /// Allows creating the first account. `None` if there was one on startup.
    setup_token: Option<Arc<str>>,
}

impl AppState {
    /// Menu and sign-out button for whoever has signed in.
    fn site(&self, user: &User) -> Site {
        Site::new("Zingy")
            .link("Customers", "/customers")
            .link("Components", "/components")
            .account(html! {
                span { (user.name) }
                (Button::new("Sign out").hx(Hx::post("/logout")))
            })
    }
}

fn routes(db: Database, setup_token: Option<String>) -> Router {
    let state = AppState {
        db,
        attempts: auth::Attempts::new(10, Duration::from_secs(15 * 60)),
        setup_token: setup_token.map(Into::into),
    };
    let login = middleware::from_fn_with_state(state.clone(), account::require_login);
    Router::new()
        .route("/", get(async || Redirect::to("/customers")))
        .route("/components", get(components))
        .route("/logout", post(account::logout))
        .merge(customers::routes())
        // Only the routes above this line require signing in.
        .route_layer(login)
        .merge(account::public_routes())
        .with_state(state)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The file is optional, but one with mistakes must not be ignored.
    if let Err(error) = dotenvy::dotenv()
        && !error.not_found()
    {
        return Err(format!("can't read .env: {error}").into());
    }
    let db = match Settings::from_env()? {
        Some(settings) => {
            println!(
                "Using SQL Server: {} on {}",
                settings.database, settings.host
            );
            Database::connect(&settings).await?
        }
        None => {
            println!("Using sample data in memory. Set DB_HOST to use SQL Server.");
            Database::in_memory()
        }
    };
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    let setup_token = if db.has_users().await? {
        None
    } else {
        Some(auth::random_token()?)
    };
    if let Some(token) = &setup_token {
        println!("Create the first account at http://localhost:{port}/setup?token={token}");
    }
    zingy::serve(routes(db, setup_token), &format!("127.0.0.1:{port}")).await?;
    Ok(())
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
