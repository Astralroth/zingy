//! Managing who can sign in. Only for administrators.

use crate::{
    AppState,
    account::{name_error, password_link},
    customers::valid_email,
    data::{Role, User, UserSaved},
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
const CHANGED: &str = "users-changed";
const TAKEN: &str = "There is already a user with this email.";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/new", get(new))
        .route("/users/{id}", get(edit).put(update))
        .route("/users/{id}/link", post(link))
}

#[derive(Deserialize, Serialize)]
struct Order {
    #[serde(default)]
    sort: String,
}

impl Order {
    fn url(sort: &str) -> String {
        let query = serde_urlencoded::to_string(Self { sort: sort.into() });
        format!("/users?{}", query.expect("text always encodes"))
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    HtmxRequest(fragment): HtmxRequest,
    Query(Order { sort }): Query<Order>,
) -> Result<Html, WebError> {
    let mut users = state.db.list_users().await?;
    // They come by name, and stay so among equals. There are never many.
    match sort.trim_start_matches('-') {
        "name" => users.sort_by_key(|u| u.name.to_lowercase()),
        "email" => users.sort_by_key(|u| u.email.to_lowercase()),
        "role" => users.sort_by_key(|u| u.role),
        "status" => users.sort_by_key(|u| !u.active),
        _ => {}
    }
    if sort.starts_with('-') {
        users.reverse();
    }
    let list = list_view(&users, &sort);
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

fn list_view(users: &[User], sort: &str) -> Html {
    let mut table = Table::new(["Name", "Email", "Role", "Status", ""]).sortable(
        ["name", "email", "role", "status", ""],
        sort,
        "#list",
        Order::url,
    );
    for u in users {
        let url = format!("/users/{}", u.id);
        let (status, tone) = if u.active {
            ("Active", Tone::Success)
        } else {
            ("Inactive", Tone::Neutral)
        };
        table = table.row([
            html! { (PersonCard::new(&u.name)) },
            html! { (u.email) },
            html! { (u.role.label()) },
            html! { (StatusDot::new(status, tone)) },
            html! {
                div.row {
                    (Button::new("Edit").id(format!("edit-{}", u.id)).label(format!("Edit {}", u.name))
                        .hx(Hx::get(&url).target("#modal")))
                    @if u.active {
                        (Button::new("Password link").id(format!("link-{}", u.id)).label(format!("Password link for {}", u.name))
                            .hx(Hx::post(format!("{url}/link")).target("#modal")
                                .confirm(format!("Create a link for {} to choose a new password?", u.name))))
                    }
                }
            },
        ]);
    }
    html! {
        div id="list" hx-get=(Order::url(sort)) hx-trigger={ (CHANGED) " from:body" }
            hx-target="this" hx-swap="outerHTML"
        { (table) }
    }
}

#[derive(Default, Deserialize)]
struct Input {
    /// The one being edited, to notice if someone else changes it meanwhile.
    #[serde(default)]
    version: i32,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    role: String,
    #[serde(default)]
    active: bool,
}

impl Input {
    fn of(user: &User) -> Self {
        Self {
            version: user.version,
            name: user.name.clone(),
            email: user.email.clone(),
            role: user.role.name().into(),
            active: user.active,
        }
    }

    fn errors(&self) -> Errors {
        let role = Role::from_name(&self.role);
        Errors {
            warning: None,
            name: name_error(&self.name),
            email: (!valid_email(&self.email)).then_some("Enter a valid email."),
            role: role.is_none().then_some("Choose a role."),
        }
    }
}

#[derive(Default)]
struct Errors {
    /// About the whole form.
    warning: Option<&'static str>,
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
        @if let Some(warning) = errors.warning { (Alert::new(warning, Tone::Warning)) }
        input type="hidden" name="version" value=(input.version);
        (Field::new("name", "Name").value(&input.name).required().max_length(80).error(errors.name))
        (Field::new("email", "Email").kind("email").value(&input.email).required().error(errors.email))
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
            (CopyText::new(link))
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
    let errors = input.errors();
    let (Some(role), None, None) = (role, errors.name, errors.email) else {
        return Ok(with_errors(None, &input, errors));
    };
    let Some(id) = state
        .db
        .create_user(&input.name, &input.email, role)
        .await?
    else {
        let email = Some(TAKEN);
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
    let text = format!("Added the user {} as {}", user.name, role.label());
    state.record(&me, &text).await;
    let link = password_link(&state, id).await?;
    Ok((Actions::new().event(CHANGED), link_view(&user, &link)).into_response())
}

async fn edit(State(state): State<AppState>, Path(id): Path<i32>) -> Result<Html, WebError> {
    let user = state.db.get_user(id).await?;
    Ok(form_view(Some(&user), &Input::of(&user), Errors::default()))
}

async fn update(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
    Form(mut input): Form<Input>,
) -> Result<Response, WebError> {
    let user = state.db.get_user(id).await?;
    input.name = input.name.trim().into();
    input.email = input.email.trim().into();
    let role = Role::from_name(&input.role);
    let mut errors = input.errors();
    let (Some(role), None, None) = (role, errors.name, errors.email) else {
        return Ok(with_errors(Some(&user), &input, errors));
    };
    let changed = User {
        name: input.name.clone(),
        email: input.email.clone(),
        role,
        active: input.active,
        version: input.version,
        ..user.clone()
    };
    match state.db.update_user(&changed).await? {
        UserSaved::Yes => {}
        UserSaved::EmailTaken => {
            errors.email = Some(TAKEN);
            return Ok(with_errors(Some(&user), &input, errors));
        }
        UserSaved::LastAdmin => {
            errors.role = Some("There must be at least one active administrator.");
            return Ok(with_errors(Some(&user), &input, errors));
        }
        UserSaved::Outdated => {
            // Not what was typed: it could undo what the other person did.
            errors.warning = Some(
                "Someone else changed this user. This is how it is now: nothing of yours was saved.",
            );
            let user = state.db.get_user(id).await?;
            return Ok(with_errors(Some(&user), &Input::of(&user), errors));
        }
    }
    if changed.email != user.email {
        tracing::info!("{} changed the email of {}", me.actor().0, user.actor().0);
    }
    let (role, active) = (changed.role.name(), changed.active);
    tracing::info!(
        "{} saved {}: {role}, active: {active}",
        me.actor().0,
        changed.actor().0
    );
    if let Some(text) = changes(&user, &changed) {
        state.record(&me, &text).await;
    }
    let text = format!("{} was saved.", changed.name);
    Ok((
        Actions::new().toast(Tone::Success, text).event(CHANGED),
        html! {},
    )
        .into_response())
}

/// What was changed about a user, without saying their email.
fn changes(before: &User, now: &User) -> Option<String> {
    let mut all = Vec::new();
    if now.name != before.name {
        all.push(format!("now called {}", now.name));
    }
    if now.email != before.email {
        all.push("another email".into());
    }
    if now.role != before.role {
        all.push(format!(
            "from {} to {}",
            before.role.label(),
            now.role.label()
        ));
    }
    if now.active != before.active {
        all.push(
            if now.active {
                "can sign in again"
            } else {
                "can't sign in any more"
            }
            .into(),
        );
    }
    (!all.is_empty()).then(|| format!("Edited the user {}: {}", before.name, all.join(", ")))
}

async fn link(
    State(state): State<AppState>,
    Extension(me): Extension<User>,
    Path(id): Path<i32>,
) -> Result<Html, WebError> {
    let user = state.db.get_user(id).await?;
    if !user.active {
        return Err(WebError::NotFound);
    }
    let link = password_link(&state, id).await?;
    tracing::info!(
        "{} created a password link for {}",
        me.actor().0,
        user.actor().0
    );
    let text = format!("Created a password link for {}", user.name);
    state.record(&me, &text).await;
    Ok(link_view(&user, &link))
}
