//! Managing the categories of the requests. Only for administrators.

use crate::{
    AppState,
    data::{Category, User},
};
use axum::{
    Extension, Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, put},
};
use serde::Deserialize;
use zingy::prelude::*;

/// Event that makes the list reload.
const CHANGED: &str = "categories-changed";
const TAKEN: &str = "There is already a category with this name.";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/categories", get(list).post(create))
        .route("/categories/new", get(new))
        .route("/categories/{id}", get(edit).put(update))
        .route("/categories/{id}/name", put(rename))
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
) -> Result<Html, WebError> {
    let list = list_view(&state.db.list_categories().await?);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page("Categories", "/categories", html! {
        div.toolbar {
            (Button::new("New category").tone(Tone::Primary).hx(Hx::get("/categories/new").target("#modal")))
        }
        (list)
    }))
}

fn list_view(categories: &[Category]) -> Html {
    let mut table = Table::new(["Name", "Status", ""])
        .empty_text("There are no categories yet. Requests will offer them once you add one.");
    for c in categories {
        let (status, tone) = if c.active {
            ("Active", Tone::Success)
        } else {
            ("Inactive", Tone::Neutral)
        };
        table = table.row([
            name_view(c.id, &c.name).to_html(),
            Badge::new(status, tone).to_html(),
            html! {
                div.row {
                    (Button::new("Edit").id(format!("edit-{}", c.id)).label(format!("Edit {}", c.name))
                        .hx(Hx::get(format!("/categories/{}", c.id)).target("#modal")))
                }
            },
        ]);
    }
    html! {
        div id="list" hx-get="/categories" hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        { (table) }
    }
}

/// The name in the list, which can be changed right there.
fn name_view(id: i32, name: &str) -> InlineEdit {
    let url = format!("/categories/{id}/name");
    InlineEdit::new(format!("category-{id}"), url, "name", "Change the name")
        .value(name)
        .max_length(50)
}

#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    name: String,
    #[serde(default)]
    active: bool,
}

impl Input {
    /// Trims the name and checks it.
    fn error(&mut self) -> Option<&'static str> {
        self.name = self.name.trim().into();
        let valid = (1..=50).contains(&self.name.chars().count());
        (!valid).then_some("Enter a name of up to 50 characters.")
    }
}

fn form_view(id: Option<i32>, input: &Input, error: Option<&str>) -> Html {
    let (title, hx) = match id {
        Some(id) => ("Edit category", Hx::put(format!("/categories/{id}"))),
        None => ("New category", Hx::post("/categories")),
    };
    let fields = html! {
        (Field::new("name", "Name").value(&input.name).required().max_length(50).error(error))
        @if id.is_some() {
            (Checkbox::new("active", "Offer it in new requests").checked(input.active))
        }
    };
    Modal::new(title, HxForm::new(hx.target("#modal"), fields).to_html()).to_html()
}

fn with_error(id: Option<i32>, input: &Input, error: &str) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        form_view(id, input, Some(error)),
    )
        .into_response()
}

/// Empty response: closes the modal, shows a toast and reloads the list.
fn saved(name: &str) -> Response {
    let toast = format!("{name} was saved.");
    (
        Actions::new().toast(Tone::Success, toast).event(CHANGED),
        html! {},
    )
        .into_response()
}

async fn new() -> Html {
    form_view(None, &Input::default(), None)
}

async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    if let Some(error) = input.error() {
        return Ok(with_error(None, &input, error));
    }
    if !state.db.create_category(&input.name).await? {
        return Ok(with_error(None, &input, TAKEN));
    }
    let text = format!("Added the category {}", input.name);
    state.record(&me, &text).await;
    Ok(saved(&input.name))
}

async fn find(state: &AppState, id: i32) -> Result<Category, WebError> {
    let categories = state.db.list_categories().await?;
    categories
        .into_iter()
        .find(|c| c.id == id)
        .ok_or(WebError::NotFound)
}

async fn edit(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Html, WebError> {
    let Category { name, active, .. } = find(&state, id).await?;
    Ok(form_view(Some(id), &Input { name, active }, None))
}

async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    let before = find(&state, id).await?;
    if let Some(error) = input.error() {
        return Ok(with_error(Some(id), &input, error));
    }
    if !save(&state, &me, &before, &input).await? {
        return Ok(with_error(Some(id), &input, TAKEN));
    }
    Ok(saved(&input.name))
}

/// Returns `false`, without saving it, if the name is taken.
async fn save(
    state: &AppState,
    me: &User,
    before: &Category,
    input: &Input,
) -> Result<bool, WebError> {
    let category = Category {
        id: before.id,
        name: input.name.clone(),
        active: input.active,
    };
    if !state.db.update_category(&category).await? {
        return Ok(false);
    }
    let mut text = format!("Edited the category {}", before.name);
    if category.name != before.name {
        text += &format!(", now {}", category.name);
    }
    if category.active != before.active {
        text += if category.active {
            ": offered again"
        } else {
            ": no longer offered"
        };
    }
    state.record(me, &text).await;
    Ok(true)
}

async fn rename(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    let before = find(&state, id).await?;
    input.active = before.active;
    let mut error = input.error();
    if error.is_none() && input.name != before.name && !save(&state, &me, &before, &input).await? {
        error = Some(TAKEN);
    }
    if let Some(error) = error {
        let view = name_view(id, &before.name).rejected(&input.name, error);
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, view.to_html()).into_response());
    }
    let view = name_view(id, &input.name).to_html();
    Ok((Actions::new().event(CHANGED), view).into_response())
}
