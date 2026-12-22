//! Managing who can sign in. Only for administrators.

use crate::{
    AppState,
    account::{name_error, password_link},
    customers::valid_email,
    data::{Role, User},
};
use axum::{
    Extension, Form, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use zingy::prelude::*;

/// Event that makes the list reload.
const CHANGED: &str = "users-changed";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/new", get(new))
        .route("/users/{id}", get(edit).put(update))
        .route("/users/{id}/link", post(link))
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
) -> Result<Html, WebError> {
    let list = list_view(&state.db.list_users().await?);
    if fragment {
        return Ok(list);
    }
    Ok(state.site(&user).page("Users", "/users", html! {
        div.toolbar {
            (Button::new("New user").tone(Tone::Primary).hx(Hx::get("/users/new").target("#modal")))
        }
        (list)
    }))
}

fn list_view(users: &[User]) -> Html {
    let mut table = Table::new(["Name", "Email", "Role", "Status", ""]);
    for u in users {
        let url = format!("/users/{}", u.id);
        let (status, tone) = if u.active {
            ("Active", Tone::Success)
        } else {
            ("Inactive", Tone::Neutral)
        };
        table = table.row([
            html! { (u.name) },
            html! { (u.email) },
            html! { (u.role.label()) },
            html! { (Badge::new(status, tone)) },
            html! {
                div.row {
                    (Button::new("Edit").label(format!("Edit {}", u.name))
                        .hx(Hx::get(&url).target("#modal")))
                    @if u.active {
                        (Button::new("Password link").label(format!("Password link for {}", u.name))
                            .hx(Hx::post(format!("{url}/link")).target("#modal")
                                .confirm(format!("Create a link for {} to choose a new password?", u.name))))
                    }
                }
            },
        ]);
    }
    html! {
        div id="list" hx-get="/users" hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        { (table) }
    }
}

#[derive(Default, Deserialize)]
struct Input {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    active: bool,
}

#[derive(Default)]
struct Errors {
    name: Option<&'static str>,
    email: Option<&'static str>,
    role: Option<&'static str>,
}

fn form_view(existing: Option<&User>, input: &Input, errors: Errors) -> Html {
    let (title, hx) = match existing {
        Some(user) => ("Edit user", Hx::put(format!("/users/{}", user.id))),
        None => ("New user", Hx::post("/users")),
    };
    let mut role = Select::new("role", "Role")
        .value(&input.role)
        .error(errors.role);
    for r in Role::ALL {
        role = role.option(r.name(), format!("{}: {}", r.label(), r.description()));
    }
    let fields = html! {
        (Field::new("name", "Name").value(&input.name).required().max_length(80).error(errors.name))
        @if let Some(user) = existing {
            p { (user.email) }
        } @else {
            (Field::new("email", "Email").kind("email").value(&input.email).required().error(errors.email))
        }
        (role)
        @if existing.is_some() { (Checkbox::new("active", "Can sign in").checked(input.active)) }
    };
    Modal::new(title, HxForm::new(hx.target("#modal"), fields).to_html()).to_html()
}

fn with_errors(existing: Option<&User>, input: &Input, errors: Errors) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        form_view(existing, input, errors),
    )
        .into_response()
}

fn link_view(user: &User, link: &str) -> Html {
    Modal::new(
        "Password link",
        html! {
            p { "Send this link to " strong { (user.name) } " so they can choose their password." }
            p { code { (link) } }
            p { "It works once, for 24 hours, and won't be shown again." }
            div.actions { (Button::new("Done").tone(Tone::Primary).close_modal()) }
        },
    )
    .to_html()
}

async fn new() -> Html {
    let input = Input {
        role: Role::Viewer.name().into(),
        ..Input::default()
    };
    form_view(None, &input, Errors::default())
}

async fn create(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    input.name = input.name.trim().into();
    input.email = input.email.trim().into();
    let role = Role::from_name(&input.role);
    let errors = Errors {
        name: name_error(&input.name),
        email: (!valid_email(&input.email)).then_some("Enter a valid email."),
        role: role.is_none().then_some("Choose a role."),
    };
    let (Some(role), None, None) = (role, errors.name, errors.email) else {
        return Ok(with_errors(None, &input, errors));
    };
    let Some(id) = state
        .db
        .create_user(&input.name, &input.email, role)
        .await?
    else {
        let email = Some("There is already a user with this email.");
        return Ok(with_errors(
            None,
            &input,
            Errors {
                email,
                ..Errors::default()
            },
        ));
    };
    let user = state.db.get_user(id).await?;
    tracing::info!(
        "{} created {} as {}",
        me.actor().0,
        user.actor().0,
        role.name()
    );
    let link = password_link(&state, id).await?;
    Ok((Actions::new().event(CHANGED), link_view(&user, &link)).into_response())
}

async fn edit(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Html, WebError> {
    let user = state.db.get_user(id).await?;
    let input = Input {
        name: user.name.clone(),
        role: user.role.name().into(),
        active: user.active,
        ..Input::default()
    };
    Ok(form_view(Some(&user), &input, Errors::default()))
}

async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    let user = state.db.get_user(id).await?;
    input.name = input.name.trim().into();
    let role = Role::from_name(&input.role);
    let errors = Errors {
        name: name_error(&input.name),
        email: None,
        role: role.is_none().then_some("Choose a role."),
    };
    let (Some(role), None) = (role, errors.name) else {
        return Ok(with_errors(Some(&user), &input, errors));
    };
    let changed = User {
        name: input.name.clone(),
        role,
        active: input.active,
        ..user.clone()
    };
    if !state.db.update_user(&changed).await? {
        let role = Some("There must be at least one active administrator.");
        return Ok(with_errors(
            Some(&user),
            &input,
            Errors {
                role,
                ..Errors::default()
            },
        ));
    }
    let (role, active) = (changed.role.name(), changed.active);
    tracing::info!(
        "{} saved {}: {role}, active: {active}",
        me.actor().0,
        changed.actor().0
    );
    let text = format!("{} was saved.", changed.name);
    Ok((
        Actions::new().toast(Tone::Success, text).event(CHANGED),
        html! {},
    )
        .into_response())
}

async fn link(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Html, WebError> {
    let user = state.db.get_user(id).await?;
    if !user.active {
        return Err(WebError::NotFound);
    }
    Ok(link_view(&user, &password_link(&state, id).await?))
}
