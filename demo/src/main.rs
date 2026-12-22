mod customers;
mod data;
#[cfg(test)]
mod tests;

use axum::{Router, extract::State, response::Redirect, routing::get};
use zingy::prelude::*;

#[derive(Clone)]
struct AppState {
    site: Site,
    customers: data::Customers,
}

fn routes() -> Router {
    let state = AppState {
        site: Site::new("Zingy")
            .link("Customers", "/customers")
            .link("Components", "/components"),
        customers: data::Customers::sample(),
    };
    Router::new()
        .route("/", get(async || Redirect::to("/customers")))
        .route("/components", get(components))
        .merge(customers::routes())
        .with_state(state)
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let port = std::env::var("PORT").unwrap_or_else(|_| "3000".into());
    zingy::serve(routes(), &format!("127.0.0.1:{port}")).await
}

/// Showcase of every component.
async fn components(State(state): State<AppState>) -> Html {
    let tones = [
        ("Neutral", Tone::Neutral),
        ("Primary", Tone::Primary),
        ("Success", Tone::Success),
        ("Warning", Tone::Warning),
        ("Danger", Tone::Danger),
    ];
    state.site.page("Components", "/components", html! {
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
