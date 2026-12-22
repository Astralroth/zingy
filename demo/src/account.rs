//! First account, signing in and signing out.

use crate::{AppState, customers::valid_email, data::User};
use axum::{
    Form, Router,
    extract::{Query, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use std::time::Duration;
use zingy::{
    auth::{SessionToken, hash_password, redirect, verify_password},
    prelude::*,
};

pub const SESSION: Duration = Duration::from_secs(12 * 60 * 60);

/// Pages available without signing in.
pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/login", get(login_page).post(login))
        .route("/setup", get(setup_page).post(setup))
}

/// Lets a request through only with a valid session, and adds its [`User`].
pub async fn require_login(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, WebError> {
    let user = match SessionToken::from_headers(request.headers()) {
        Some(token) => state.db.session_user(&token.digest()).await?,
        None => None,
    };
    let Some(user) = user else {
        return Ok(redirect(request.headers(), "/login"));
    };
    request.extensions_mut().insert::<User>(user);
    let mut response = next.run(request).await;
    // Nothing private stays in the browser after signing out.
    let no_store = HeaderValue::from_static("no-store");
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, no_store);
    Ok(response)
}

/// Page without a menu, for people who haven't signed in.
fn public_page(title: &str, content: Html) -> Html {
    Site::new("Zingy").page(title, "", html! { div.narrow { (content) } })
}

async fn start_session(state: &AppState, user_id: i32) -> Result<Response, WebError> {
    let token = SessionToken::new()?;
    state
        .db
        .create_session(&token.digest(), user_id, SESSION)
        .await?;
    let go_home = [("hx-redirect", "/")];
    Ok(([(header::SET_COOKIE, token.cookie(SESSION))], go_home).into_response())
}

#[derive(Deserialize)]
struct Login {
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

fn login_form(email: &str, error: Option<&str>) -> Html {
    let fields = html! {
        @if let Some(error) = error { (Alert::new(error, Tone::Danger)) }
        (Field::new("email", "Email").kind("email").value(email).autocomplete("username").required())
        (Field::new("password", "Password").kind("password").autocomplete("current-password").required())
    };
    let hx = Hx::post("/login").target("this").swap("outerHTML");
    HxForm::new(hx, fields)
        .save_text("Sign in")
        .without_cancel()
        .to_html()
}

async fn login_page(State(state): State<AppState>) -> Result<Html, WebError> {
    Ok(public_page(
        "Sign in",
        html! {
            @if state.db.has_users().await? {
                (Card::new(login_form("", None)))
            } @else {
                (Alert::new(
                    "There are no accounts yet. Open the setup link shown in the server's console.",
                    Tone::Warning,
                ))
            }
        },
    ))
}

async fn login(
    State(state): State<AppState>,
    Form(input): Form<Login>,
) -> Result<Response, WebError> {
    let email = input.email.trim();
    let failed =
        |status: StatusCode, error| Ok((status, login_form(email, Some(error))).into_response());
    const WRONG: &str = "Wrong email or password.";
    if email.len() > 254 {
        return failed(StatusCode::UNPROCESSABLE_ENTITY, WRONG);
    }
    let key = email.to_lowercase();
    if !state.attempts.allow(&key) {
        let error = "Too many attempts. Try again in 15 minutes.";
        return failed(StatusCode::TOO_MANY_REQUESTS, error);
    }
    let (user, hash) = state.db.find_login(email).await?.unzip();
    let correct = verify_password(input.password, hash).await?;
    let Some(user) = user.filter(|_| correct) else {
        return failed(StatusCode::UNPROCESSABLE_ENTITY, WRONG);
    };
    state.attempts.clear(&key);
    start_session(&state, user.id).await
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, WebError> {
    if let Some(token) = SessionToken::from_headers(&headers) {
        state.db.delete_session(&token.digest()).await?;
    }
    let clear = [(header::SET_COOKIE, SessionToken::clear_cookie())];
    Ok((clear, redirect(&headers, "/login")).into_response())
}

#[derive(Default, Deserialize)]
struct Setup {
    #[serde(default)]
    token: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    repeat: String,
}

#[derive(Default)]
struct SetupErrors {
    name: Option<&'static str>,
    email: Option<&'static str>,
    password: Option<&'static str>,
    repeat: Option<&'static str>,
}

impl Setup {
    fn validate(&mut self) -> Result<(), SetupErrors> {
        self.name = self.name.trim().into();
        self.email = self.email.trim().into();
        let errors = SetupErrors {
            name: (!(1..=80).contains(&self.name.chars().count()))
                .then_some("Enter a name of up to 80 characters."),
            email: (!valid_email(&self.email)).then_some("Enter a valid email."),
            password: (!(12..=128).contains(&self.password.chars().count()))
                .then_some("Use between 12 and 128 characters."),
            repeat: (self.password != self.repeat).then_some("The passwords don't match."),
        };
        let SetupErrors {
            name: None,
            email: None,
            password: None,
            repeat: None,
        } = errors
        else {
            return Err(errors);
        };
        Ok(())
    }
}

fn setup_form(input: &Setup, errors: SetupErrors) -> Html {
    let fields = html! {
        input type="hidden" name="token" value=(input.token);
        (Field::new("name", "Name").value(&input.name).autocomplete("name")
            .max_length(80).required().error(errors.name))
        (Field::new("email", "Email").kind("email").value(&input.email).autocomplete("username")
            .required().error(errors.email))
        (Field::new("password", "Password (12 characters or more)").kind("password")
            .autocomplete("new-password").required().error(errors.password))
        (Field::new("repeat", "Repeat the password").kind("password")
            .autocomplete("new-password").required().error(errors.repeat))
    };
    let hx = Hx::post("/setup").target("this").swap("outerHTML");
    HxForm::new(hx, fields)
        .save_text("Create account")
        .without_cancel()
        .to_html()
}

/// The page only exists for whoever has the link, until the first account is created.
async fn check_setup(state: &AppState, token: &str) -> Result<(), WebError> {
    let valid = state.setup_token.as_deref() == Some(token);
    if valid && !state.db.has_users().await? {
        Ok(())
    } else {
        Err(WebError::NotFound)
    }
}

#[derive(Deserialize)]
struct SetupLink {
    #[serde(default)]
    token: String,
}

async fn setup_page(
    State(state): State<AppState>,
    Query(SetupLink { token }): Query<SetupLink>,
) -> Result<Html, WebError> {
    check_setup(&state, &token).await?;
    let form = setup_form(
        &Setup {
            token,
            ..Setup::default()
        },
        SetupErrors::default(),
    );
    Ok(public_page(
        "Create the first account",
        html! { (Card::new(form)) },
    ))
}

async fn setup(
    State(state): State<AppState>,
    Form(mut input): Form<Setup>,
) -> Result<Response, WebError> {
    check_setup(&state, &input.token).await?;
    if let Err(errors) = input.validate() {
        let form = setup_form(&input, errors);
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    let hash = hash_password(input.password).await?;
    if !state
        .db
        .create_first_user(&input.name, &input.email, &hash)
        .await?
    {
        return Err(WebError::NotFound);
    }
    let (user, _) = state
        .db
        .find_login(&input.email)
        .await?
        .ok_or(WebError::NotFound)?;
    start_session(&state, user.id).await
}
