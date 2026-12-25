//! What the guide shows. It is here so that it always builds.
#![allow(dead_code)]

use axum::{
    Form, Router,
    extract::Path,
    http::{StatusCode, header},
    middleware,
    response::{IntoResponse, Response},
    routing::get,
};
use zingy::{Live, prelude::*};

pub const SOURCE: &str = include_str!("snippets.rs");

pub fn tasks() -> Html {
    TodoList::new("tasks", "Before Friday", "/tasks")
        .item(TodoItem::new("Order the laptops", "/tasks/1").done(true))
        .item(TodoItem::new("Call the supplier", "/tasks/2"))
        .item(TodoItem::new("Water the plants", "/tasks/3"))
        .to_html()
}

#[derive(serde::Deserialize)]
pub struct NewTask {
    #[serde(default)]
    text: String,
}

pub async fn add_task(Form(new): Form<NewTask>) -> Response {
    let text = new.text.trim();
    if text.is_empty() {
        let error = html! { "Enter what has to be done." };
        return (StatusCode::UNPROCESSABLE_ENTITY, error).into_response();
    }
    TodoItem::new(text, "/tasks/4").to_html().into_response()
}

pub fn click() -> Html {
    let hx = Hx::get("/stock/lamp").target("#stock").swap("outerHTML");
    html! {
        div.row {
            (Button::new("Check again").tone(Tone::Primary).hx(hx))
            (stock(12))
        }
    }
}

pub async fn check_stock() -> Html {
    stock(11)
}

pub fn stock(count: u32) -> Html {
    html! {
        span id="stock" { (count) " lamps left" }
    }
}

fn site() -> Site {
    Site::new("Orders")
        .description("The orders of the shop.")
        .link("Orders", "/orders")
        .link("Customers", "/customers")
        .account(ThemeButton::new().to_html())
}

async fn orders() -> Html {
    let content = html! {
        (Card::new(html! { p { "There are none yet." } }).title("Today"))
    };
    site().page("Orders", "/orders", content)
}

async fn order(HtmxRequest(fragment): HtmxRequest, Path(id): Path<u32>) -> Html {
    let detail = html! { p { "Two laptops." } };
    if fragment {
        return detail;
    }
    site().page(&format!("Order {id}"), "/orders", detail)
}

#[derive(serde::Deserialize)]
struct Customer {
    #[serde(default)]
    name: String,
}

fn customer_form(name: &str, error: Option<&str>) -> Html {
    let field = Field::new("name", "Name").value(name).error(error);
    let hx = Hx::post("/customers").target("this").swap("outerHTML");
    HxForm::new(hx, field.to_html()).without_cancel().to_html()
}

async fn create_customer(Form(customer): Form<Customer>) -> Result<Response, WebError> {
    let name = customer.name.trim();
    if name.is_empty() {
        let form = customer_form(name, Some("Enter a name."));
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    // Save it here.
    let actions = Actions::new()
        .toast(Tone::Success, "The customer was created.")
        .event("customers-changed");
    Ok((actions, customer_form("", None)).into_response())
}

struct Contact {
    name: String,
    email: String,
}

/// The form of a contact, with `c` as it is now.
fn contact_fields(f: &mut Fields, c: &Contact) -> Contact {
    let email = Field::new("email", "Email").kind("email").required();
    Contact {
        name: f.add(
            Field::new("name", "Name").required().max_length(80),
            &c.name,
        ),
        email: f.add(email, &c.email),
    }
}

fn contact_form(form: &Fields) -> Html {
    let hx = Hx::post("/contacts").target("this").swap("outerHTML");
    HxForm::new(hx, form.to_html()).without_cancel().to_html()
}

pub async fn add_contact(Form(sent): Form<Vec<(String, String)>>) -> Response {
    let blank = Contact {
        name: String::new(),
        email: String::new(),
    };
    match Fields::read(sent, |f| contact_fields(f, &blank)) {
        Err(form) => (form.status(), contact_form(&form)).into_response(),
        Ok((contact, _)) => {
            // Save it here.
            let text = format!("{} was added, with {}.", contact.name, contact.email);
            let empty = Fields::new(|f| contact_fields(f, &blank));
            let actions = Actions::new().toast(Tone::Success, text);
            (actions, contact_form(&empty)).into_response()
        }
    }
}

fn customer_list(names: &[String]) -> Html {
    html! {
        ul hx-get="/customers/list" hx-trigger="customers-changed from:body" {
            @for name in names { li { (name) } }
        }
    }
}

fn live_routes(live: Live) -> Router {
    let listening = live.clone();
    let routes = Router::new()
        .route("/", get(orders))
        .route("/live", get(async move || listening.listen()));
    live.announcing(routes)
}

fn live_site() -> Site {
    Site::new("Orders").live("/live")
}

fn own_look() -> Site {
    Site::new("Orders").stylesheet("/theme.css")
}

fn own_theme(routes: Router) -> Router {
    let css = [(header::CONTENT_TYPE, "text/css; charset=utf-8")];
    let theme = include_str!("../../zingy/examples/theme.css");
    routes.route("/theme.css", get(async move || (css, theme)))
}

fn in_spanish() -> Site {
    Site::new("Pedidos")
        .lang("es")
        .menu_text("Menú")
        .skip_text("Ir al contenido")
        .cancel_text("Cancelar")
        .error_texts(ErrorTexts {
            offline: "No se puede conectar con el servidor.".into(),
            ..ErrorTexts::default()
        })
}

fn protected(routes: Router) -> Router {
    routes.route_layer(middleware::from_fn(require_login))
}

async fn require_login(request: axum::extract::Request, next: middleware::Next) -> Response {
    // Look for the session here, and answer with the page to sign in if there is none.
    next.run(request).await
}
