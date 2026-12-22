//! Listing, creating, editing and deleting customers.

use crate::{
    AppState,
    account::only,
    data::{Customer, Page, Role, User},
};
use axum::{
    Extension, Form, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use zingy::prelude::*;

/// Event that makes the list reload.
const CHANGED: &str = "customers-changed";

pub fn routes() -> Router<AppState> {
    let editing = Router::new()
        .route("/customers", post(create))
        .route("/customers/new", get(new))
        .route("/customers/{id}", get(edit).put(update).delete(delete));
    Router::new()
        .route("/customers", get(list))
        .merge(only(Role::Editor, editing))
}

#[derive(Deserialize, Serialize)]
struct Filter {
    #[serde(default)]
    q: String,
    #[serde(default = "first_page")]
    page: usize,
}

fn first_page() -> usize {
    1
}

fn list_url(q: &str, page: usize) -> String {
    let query = serde_urlencoded::to_string(Filter { q: q.into(), page });
    format!(
        "/customers?{}",
        query.expect("text and numbers always encode")
    )
}

#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    active: bool,
}

#[derive(Default)]
struct Errors {
    name: Option<&'static str>,
    email: Option<&'static str>,
}

impl Input {
    /// Trims whitespace and checks the fields.
    fn validate(&mut self) -> Result<(), Errors> {
        self.name = self.name.trim().into();
        self.email = self.email.trim().into();
        let errors = Errors {
            name: match self.name.chars().count() {
                0 => Some("Enter a name."),
                1..=80 => None,
                _ => Some("Use 80 characters or fewer."),
            },
            email: (!valid_email(&self.email))
                .then_some("Enter a valid email, like ana@example.com."),
        };
        if errors.name.is_none() && errors.email.is_none() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

pub fn valid_email(email: &str) -> bool {
    email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(user, domain)| !user.is_empty() && domain.contains('.'))
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(filter): Query<Filter>,
) -> Result<Html, WebError> {
    let page = state.db.search_customers(&filter.q, filter.page).await?;
    let can_edit = user.role >= Role::Editor;
    let list = list_view(&filter.q, &page, can_edit);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page("Customers", "/customers", html! {
        div."row toolbar" {
            (SearchBox::new("/customers", "#list").value(&filter.q).label("Search by name or email"))
            @if can_edit { (Button::new("New customer").tone(Tone::Primary).hx(Hx::get("/customers/new").target("#modal"))) }
        }
        (list)
    }))
}

fn list_view(q: &str, page: &Page, can_edit: bool) -> Html {
    let mut table =
        Table::new(["Name", "Email", "Status", ""]).empty_text("No customers match your search.");
    for c in &page.customers {
        let url = format!("/customers/{}", c.id);
        let (status, tone) = if c.active {
            ("Active", Tone::Success)
        } else {
            ("Inactive", Tone::Neutral)
        };
        table = table.row([
            html! { (c.name) },
            html! { (c.email) },
            html! { (Badge::new(status, tone)) },
            html! {
                @if can_edit { div.row {
                    (Button::new("Edit").label(format!("Edit {}", c.name))
                        .hx(Hx::get(&url).target("#modal")))
                    (Button::new("Delete").label(format!("Delete {}", c.name)).tone(Tone::Danger)
                        .hx(Hx::delete(&url).swap("none").confirm(format!("Delete {}?", c.name))))
                } }
            },
        ]);
    }
    html! {
        div id="list" hx-get=(list_url(q, page.current)) hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            (table)
            (Pagination::new(page.current, page.total, "#list", |n| list_url(q, n)))
        }
    }
}

fn form_view(id: Option<i32>, input: &Input, errors: Errors) -> Html {
    let (title, hx) = match id {
        Some(id) => ("Edit customer", Hx::put(format!("/customers/{id}"))),
        None => ("New customer", Hx::post("/customers")),
    };
    let fields = html! {
        (Field::new("name", "Name").value(&input.name).required().max_length(80).error(errors.name))
        (Field::new("email", "Email").kind("email").value(&input.email).required().error(errors.email))
        (Checkbox::new("active", "Active customer").checked(input.active))
    };
    Modal::new(title, HxForm::new(hx.target("#modal"), fields).to_html()).to_html()
}

fn with_errors(id: Option<i32>, input: &Input, errors: Errors) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        form_view(id, input, errors),
    )
        .into_response()
}

/// Empty response: closes the modal, shows a toast and reloads the list.
fn done(text: String) -> Response {
    (
        Actions::new().toast(Tone::Success, text).event(CHANGED),
        html! {},
    )
        .into_response()
}

async fn new() -> Html {
    form_view(
        None,
        &Input {
            active: true,
            ..Input::default()
        },
        Errors::default(),
    )
}

async fn create(
    State(state): State<AppState>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    if let Err(errors) = input.validate() {
        return Ok(with_errors(None, &input, errors));
    }
    state
        .db
        .create_customer(&input.name, &input.email, input.active)
        .await?;
    Ok(done(format!("{} was added.", input.name)))
}

async fn edit(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Html, WebError> {
    let Customer {
        name,
        email,
        active,
        ..
    } = state.db.get_customer(id).await?;
    Ok(form_view(
        Some(id),
        &Input {
            name,
            email,
            active,
        },
        Errors::default(),
    ))
}

async fn update(
    State(state): State<AppState>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    if let Err(errors) = input.validate() {
        return Ok(with_errors(Some(id), &input, errors));
    }
    let message = format!("{} was saved.", input.name);
    let Input {
        name,
        email,
        active,
    } = input;
    state
        .db
        .update_customer(Customer {
            id,
            name,
            email,
            active,
        })
        .await?;
    Ok(done(message))
}

async fn delete(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Response, WebError> {
    let customer = state.db.get_customer(id).await?;
    state.db.delete_customer(id).await?;
    Ok(done(format!("{} was deleted.", customer.name)))
}
