//! Listing, creating, editing and deleting customers.

mod import;

use crate::{
    AppState,
    account::only,
    data::{Customer, CustomerOrder, PER_PAGE, Page, Role, User},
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
        .route("/customers/delete", post(delete_several))
        .route("/customers/import", get(import::new).post(import::create))
        .route("/customers/{id}", get(edit).put(update).delete(delete));
    Router::new()
        .route("/customers", get(list))
        .merge(only(Role::Editor, editing))
}

#[derive(Deserialize, Serialize)]
struct Filter {
    #[serde(default)]
    q: String,
    /// See [`CustomerOrder::from_name`].
    #[serde(default)]
    sort: String,
    #[serde(default = "first_page")]
    page: usize,
}

fn first_page() -> usize {
    1
}

fn list_url(q: &str, sort: &str, page: usize) -> String {
    let (q, sort) = (q.into(), sort.into());
    let query = serde_urlencoded::to_string(Filter { q, sort, page });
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
    /// The one being edited, to notice if someone else changes it meanwhile.
    #[serde(default)]
    version: i32,
}

#[derive(Default)]
struct Errors {
    /// What the customer says now, if someone else changed it.
    changed: Option<Customer>,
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
            changed: None,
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
    Query(mut filter): Query<Filter>,
) -> Result<Html, WebError> {
    let order = CustomerOrder::from_name(&filter.sort).unwrap_or_else(|| {
        filter.sort = "name".into();
        CustomerOrder::default()
    });
    let page = state
        .db
        .search_customers(&filter.q, order, filter.page)
        .await?;
    let can_edit = user.role >= Role::Editor;
    let list = list_view(&filter, &page, can_edit);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page("Customers", "/customers", html! {
        div."row toolbar" {
            (SearchBox::new("/customers", "#list").value(&filter.q).label("Search by name or email")
                .include("#list [name=sort]"))
            @if can_edit {
                (Button::new("Import").hx(Hx::get("/customers/import").target("#modal")))
                (Button::new("New customer").tone(Tone::Primary).hx(Hx::get("/customers/new").target("#modal")))
            }
        }
        (list)
    }))
}

fn list_view(Filter { q, sort, .. }: &Filter, page: &Page<Customer>, can_edit: bool) -> Html {
    let mut table = Table::new(["Name", "Email", "Status", ""])
        .empty_text("No customers match your search.")
        .sortable(["name", "email", "status", ""], sort, "#list", |sort| {
            list_url(q, sort, 1)
        });
    if can_edit {
        let delete = Hx::post("/customers/delete")
            .swap("none")
            .confirm("Delete the customers you chose ({count})?");
        let button = Button::new("Delete").tone(Tone::Danger).hx(delete);
        table = table.selectable(Selection::new("id").button(button));
    }
    for c in &page.rows {
        let url = format!("/customers/{}", c.id);
        let (status, tone) = if c.active {
            ("Active", Tone::Success)
        } else {
            ("Inactive", Tone::Neutral)
        };
        let cells = [
            html! { (c.name) },
            html! { (c.email) },
            html! { (Badge::new(status, tone)) },
            html! {
                @if can_edit { div.row {
                    (Button::new("Edit").id(format!("edit-{}", c.id)).label(format!("Edit {}", c.name))
                        .hx(Hx::get(&url).target("#modal")))
                    (Button::new("Delete").id(format!("delete-{}", c.id)).label(format!("Delete {}", c.name)).tone(Tone::Danger)
                        .hx(Hx::delete(&url).swap("none").confirm(format!("Delete {}?", c.name))))
                } }
            },
        ];
        table = if can_edit {
            table.selectable_row(c.id, format!("Select {}", c.name), cells)
        } else {
            table.row(cells)
        };
    }
    html! {
        div id="list" hx-get=(list_url(q, sort, page.current)) hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        {
            input type="hidden" name="sort" value=(sort);
            (table)
            (Pagination::new(page.current, page.total, "#list", |n| list_url(q, sort, n)))
        }
    }
}

fn form_view(id: Option<i32>, input: &Input, errors: Errors) -> Html {
    let (title, hx) = match id {
        Some(id) => ("Edit customer", Hx::put(format!("/customers/{id}"))),
        None => ("New customer", Hx::post("/customers")),
    };
    let fields = html! {
        @if let Some(c) = &errors.changed {
            (Alert::new(format!(
                "Someone else changed this customer. It now says: {}, {}, {}. Save again to replace it with yours.",
                c.name, c.email, if c.active { "active" } else { "inactive" },
            ), Tone::Warning))
        }
        input type="hidden" name="version" value=(input.version);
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
    Extension(me): Extension<User>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    if let Err(errors) = input.validate() {
        return Ok(with_errors(None, &input, errors));
    }
    state
        .db
        .create_customer(&input.name, &input.email, input.active)
        .await?;
    let text = format!("Added the customer {}", input.name);
    state.record(&me, &text).await;
    Ok(done(format!("{} was added.", input.name)))
}

async fn edit(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Html, WebError> {
    let c = state.db.get_customer(id).await?;
    let input = Input {
        name: c.name,
        email: c.email,
        active: c.active,
        version: c.version,
    };
    Ok(form_view(Some(id), &input, Errors::default()))
}

async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    if let Err(errors) = input.validate() {
        return Ok(with_errors(Some(id), &input, errors));
    }
    let customer = Customer {
        id,
        name: input.name.clone(),
        email: input.email.clone(),
        active: input.active,
        version: input.version,
    };
    if !state.db.update_customer(customer).await? {
        let current = state.db.get_customer(id).await?;
        input.version = current.version;
        let errors = Errors {
            changed: Some(current),
            ..Errors::default()
        };
        return Ok(with_errors(Some(id), &input, errors));
    }
    let text = format!("Edited the customer {}", input.name);
    state.record(&me, &text).await;
    Ok(done(format!("{} was saved.", input.name)))
}

async fn delete(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
) -> Result<Response, WebError> {
    let customer = state.db.get_customer(id).await?;
    state.db.delete_customer(id).await?;
    let text = format!("Deleted the customer {}", customer.name);
    state.record(&me, &text).await;
    Ok(done(format!("{} was deleted.", customer.name)))
}

/// The ones chosen in the list. Any that someone else already deleted is ignored.
async fn delete_several(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Form(fields): Form<Vec<(String, String)>>,
) -> Result<Response, WebError> {
    let ids = fields.iter().filter(|(name, _)| name == "id");
    let ids: Vec<i32> = ids.filter_map(|(_, id)| id.parse().ok()).collect();
    // There are never more in the list.
    if ids.is_empty() || ids.len() > PER_PAGE {
        return Ok(StatusCode::BAD_REQUEST.into_response());
    }
    let names = state.db.delete_customers(&ids).await?;
    for name in &names {
        let text = format!("Deleted the customer {name}");
        state.record(&me, &text).await;
    }
    Ok(done(match &names[..] {
        [] => "They were already deleted.".into(),
        [name] => format!("{name} was deleted."),
        _ => format!("{} customers were deleted.", names.len()),
    }))
}
