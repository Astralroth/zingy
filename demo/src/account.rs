//! Signing in and out, and choosing a password.

use crate::{
    AppState,
    customers::valid_email,
    data::{Role, User},
};
use axum::{
    Extension, Form, Router,
    extract::{Query, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use std::time::Duration;
use zingy::{
    Actor, ClientIp,
    auth::{
        Attempts, SessionToken, SharedAttempts, digest, hash_password, random_token, redirect,
        verify_password,
    },
    prelude::*,
};

const WINDOW: Duration = Duration::from_secs(15 * 60);

/// Where a limit counts its attempts.
#[derive(Clone)]
enum Limit {
    /// With the sample data there is only one copy of the application.
    Own(Attempts),
    /// The ones of all the copies.
    Shared(SharedAttempts),
}

impl Limit {
    async fn allow(&self, key: &str) -> Result<bool, WebError> {
        match self {
            Self::Own(attempts) => Ok(attempts.allow(key)),
            Self::Shared(attempts) => attempts.allow(key).await,
        }
    }

    async fn clear(&self, key: &str) {
        match self {
            Self::Own(attempts) => attempts.clear(key),
            Self::Shared(attempts) => {
                if let Err(error) = attempts.clear(key).await {
                    // What they came for is already done.
                    tracing::warn!("the attempts can't be cleared, and still count: {error}");
                }
            }
        }
    }
}

/// How many times each thing can be tried every 15 minutes.
#[derive(Clone)]
pub struct Limits {
    /// Per account and address: whoever is guessing doesn't lock out the owner.
    pair: Limit,
    /// Per account, for attacks from many addresses.
    account: Limit,
    /// Per address, for attacks on many accounts. High, because a whole office
    /// can share one.
    address: Limit,
    change: Limit,
}

impl Limits {
    pub fn new(shared: Option<zingy::Database>) -> Self {
        let limit = |name: &str, max| match &shared {
            // The other copies can have an older version: never change the names.
            Some(db) => {
                let name = format!("demo {name}");
                Limit::Shared(SharedAttempts::new(db.clone(), name, max, WINDOW))
            }
            None => Limit::Own(Attempts::new(max, WINDOW)),
        };
        Self {
            pair: limit("pair", 10),
            account: limit("account", 50),
            address: limit("address", 100),
            change: limit("change", 10),
        }
    }

    pub async fn prepare(&self) -> Result<(), WebError> {
        match &self.pair {
            // They all have the same table.
            Limit::Shared(attempts) => attempts.prepare().await,
            Limit::Own(_) => Ok(()),
        }
    }

    async fn allow(&self, email: &str, address: &str) -> Result<bool, WebError> {
        Ok(self.address.allow(address).await?
            && self.pair.allow(&format!("{email} {address}")).await?
            && self.account.allow(email).await?)
    }

    async fn clear(&self, email: &str, address: &str) {
        self.pair.clear(&format!("{email} {address}")).await;
        self.account.clear(email).await;
    }
}

pub const SESSION: Duration = Duration::from_secs(12 * 60 * 60);
/// How long the links to choose a password, or to create the first account, work.
const LINK: Duration = Duration::from_secs(24 * 60 * 60);
const TOO_MANY: &str = "Too many attempts. Try again in 15 minutes.";

/// Pages available without signing in.
pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/login", get(login_page).post(login))
        .route("/setup", get(setup_page).post(setup))
        .route("/password", get(password_page).post(choose_password))
}

/// Pages about whoever has signed in.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/account", get(account_page).post(change_password))
        .route("/account/emails", post(set_emails))
        .route("/account/sessions", post(close_others))
        .route("/logout", post(logout))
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
        return Ok(redirect(request.headers(), &login_url(&request)));
    };
    let actor = user.actor();
    request.extensions_mut().insert::<User>(user);
    let mut response = next.run(request).await;
    response.extensions_mut().insert::<Actor>(actor);
    // Nothing private stays in the browser after signing out.
    let no_store = HeaderValue::from_static("no-store");
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, no_store);
    Ok(response)
}

/// Sign-in page that then opens the one requested, such as the link in an email.
fn login_url(request: &Request) -> String {
    let headers = request.headers();
    let url = if headers.contains_key("hx-request") {
        // The page where they were. Only what follows the server's name matters.
        let page = headers
            .get("hx-current-url")
            .and_then(|url| url.to_str().ok());
        let page = page.and_then(|url| url.split_once("://")?.1.split_once('/'));
        page.map(|(_, path)| format!("/{path}"))
    } else {
        let is_page = request.method() == Method::GET;
        is_page.then(|| request.uri().to_string())
    };
    let Some(url) = url.filter(|url| url != "/" && is_local(url)) else {
        return "/login".into();
    };
    let query = serde_urlencoded::to_string([("next", url)]);
    format!("/login?{}", query.expect("text always encodes"))
}

/// Whether an address belongs to this application. Browsers read `\` as `/` and
/// ignore tabs and line breaks, so `//other.site` can be disguised.
fn is_local(url: &str) -> bool {
    url.len() <= 1000
        && url.starts_with('/')
        && !url.starts_with("//")
        && !url.contains(|c: char| c == '\\' || c.is_control())
}

/// Limits some routes to a role, or a higher one. They must also go through
/// [`require_login`].
pub fn only(role: Role, routes: Router<AppState>) -> Router<AppState> {
    let check = move |Extension(user): Extension<User>, request: Request, next: Next| async move {
        if user.role >= role {
            Ok(next.run(request).await)
        } else {
            Err(WebError::Forbidden)
        }
    };
    routes.route_layer(middleware::from_fn(check))
}

/// Page without a menu, for people who haven't signed in.
fn public_page(title: &str, content: Html) -> Html {
    Site::new("Zingy").page(title, "", html! { div.narrow { (content) } })
}

async fn start_session(state: &AppState, user: &User, next: &str) -> Result<Response, WebError> {
    let token = SessionToken::new()?;
    state
        .db
        .create_session(&token.digest(), user.id, SESSION)
        .await?;
    let go = [("hx-redirect", if is_local(next) { next } else { "/" })];
    let cookie = [(header::SET_COOKIE, token.cookie(SESSION))];
    Ok((cookie, go, Extension(user.actor())).into_response())
}

/// Form that replaces itself with the response.
pub fn own_form(url: &str, save: &str, fields: Html) -> Html {
    let hx = Hx::post(url).target("this").swap("outerHTML");
    HxForm::new(hx, fields)
        .save_text(save)
        .without_cancel()
        .to_html()
}

#[derive(Deserialize)]
struct Login {
    /// Page to open afterwards.
    #[serde(default)]
    next: String,
    #[serde(default)]
    email: String,
    #[serde(default)]
    password: String,
}

fn login_form(next: &str, email: &str, error: Option<&str>) -> Html {
    own_form(
        "/login",
        "Sign in",
        html! {
            @if let Some(error) = error { (Alert::new(error, Tone::Danger)) }
            input type="hidden" name="next" value=(next);
            (Field::new("email", "Email").kind("email").value(email).autocomplete("username").required())
            (Field::new("password", "Password").kind("password").autocomplete("current-password").required())
        },
    )
}

#[derive(Deserialize)]
struct Destination {
    #[serde(default)]
    next: String,
}

async fn login_page(
    State(state): State<AppState>,
    Query(Destination { next }): Query<Destination>,
) -> Result<Html, WebError> {
    Ok(public_page(
        "Sign in",
        html! {
            @if state.db.has_users().await? {
                (Card::new(login_form(&next, "", None)))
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
    client: ClientIp,
    Form(input): Form<Login>,
) -> Result<Response, WebError> {
    let email = input.email.trim();
    let failed = |status: StatusCode, error| {
        Ok((status, login_form(&input.next, email, Some(error))).into_response())
    };
    const WRONG: &str = "Wrong email or password.";
    if email.len() > 254 {
        return failed(StatusCode::UNPROCESSABLE_ENTITY, WRONG);
    }
    let key = email.to_lowercase();
    let address = client.key();
    if !state.limits.allow(&key, &address).await? {
        tracing::warn!("sign-in blocked from {address}: too many attempts");
        return failed(StatusCode::TOO_MANY_REQUESTS, TOO_MANY);
    }
    let (user, hash) = state.db.find_login(email).await?.unzip();
    // Not what was typed: some people write their password in the wrong field.
    let account = user
        .as_ref()
        .map_or("unknown account".into(), |u| u.actor().0);
    let correct = verify_password(input.password, hash.filter(|h| !h.is_empty())).await?;
    let Some(user) = user.filter(|user| correct && user.active) else {
        tracing::warn!("sign-in failed from {address}: {account}");
        return failed(StatusCode::UNPROCESSABLE_ENTITY, WRONG);
    };
    state.limits.clear(&key, &address).await;
    start_session(&state, &user, &input.next).await
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Result<Response, WebError> {
    if let Some(token) = SessionToken::from_headers(&headers) {
        state.db.delete_session(&token.digest()).await?;
    }
    let clear = [(header::SET_COOKIE, SessionToken::clear_cookie())];
    Ok((clear, redirect(&headers, "/login")).into_response())
}

/// The two fields for choosing a password.
#[derive(Default, Deserialize)]
struct NewPassword {
    #[serde(default)]
    password: String,
    #[serde(default)]
    repeat: String,
}

impl NewPassword {
    /// Errors of each field.
    fn errors(&self) -> [Option<&'static str>; 2] {
        [
            (!(12..=128).contains(&self.password.chars().count()))
                .then_some("Use between 12 and 128 characters."),
            (self.password != self.repeat).then_some("The passwords don't match."),
        ]
    }

    fn fields(errors: [Option<&'static str>; 2]) -> Html {
        html! {
            (Field::new("password", "New password (12 characters or more)").kind("password")
                .autocomplete("new-password").required().error(errors[0]))
            // Each form has some of these.
            (PasswordStrength::new("password").avoid(["name", "email", "current"]))
            (Field::new("repeat", "Repeat the password").kind("password")
                .autocomplete("new-password").required().error(errors[1]))
        }
    }
}

#[derive(Default, Deserialize)]
struct Setup {
    #[serde(default)]
    token: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
    #[serde(flatten)]
    new: NewPassword,
}

type SetupErrors = (
    Option<&'static str>,
    Option<&'static str>,
    [Option<&'static str>; 2],
);

fn setup_form(input: &Setup, (name, email, password): SetupErrors) -> Html {
    own_form(
        "/setup",
        "Create account",
        html! {
            input type="hidden" name="token" value=(input.token);
            (Field::new("name", "Name").value(&input.name).autocomplete("name")
                .max_length(80).required().error(name))
            (Field::new("email", "Email").kind("email").value(&input.email).autocomplete("username")
                .required().error(email))
            (NewPassword::fields(password))
        },
    )
}

/// A link to create the first account. Each copy of the application has its own, for 24 hours, and
/// any of them accepts it.
pub async fn setup_link(state: &AppState) -> Result<String, WebError> {
    let token = random_token()?;
    state.db.create_setup_link(&digest(&token), LINK).await?;
    Ok(format!("{}/setup?token={token}", state.public_url))
}

/// The page only exists for whoever has the link, until the first account is created.
async fn check_setup(state: &AppState, token: &str) -> Result<(), WebError> {
    if state.db.is_setup_link(&digest(token)).await? && !state.db.has_users().await? {
        Ok(())
    } else {
        Err(WebError::NotFound)
    }
}

#[derive(Deserialize)]
struct Link {
    #[serde(default)]
    token: String,
}

async fn setup_page(
    State(state): State<AppState>,
    Query(Link { token }): Query<Link>,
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

pub fn name_error(name: &str) -> Option<&'static str> {
    (!(1..=80).contains(&name.chars().count())).then_some("Enter a name of up to 80 characters.")
}

async fn setup(
    State(state): State<AppState>,
    Form(mut input): Form<Setup>,
) -> Result<Response, WebError> {
    check_setup(&state, &input.token).await?;
    input.name = input.name.trim().into();
    input.email = input.email.trim().into();
    let email = (!valid_email(&input.email)).then_some("Enter a valid email.");
    let errors = (name_error(&input.name), email, input.new.errors());
    if errors != SetupErrors::default() {
        let form = setup_form(&input, errors);
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    let hash = hash_password(input.new.password).await?;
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
    start_session(&state, &user, "/").await
}

/// Creates a link for someone to choose their password. It works once, for 24 hours.
pub async fn password_link(state: &AppState, user_id: i32) -> Result<String, WebError> {
    let token = random_token()?;
    state
        .db
        .create_password_link(&digest(&token), user_id, LINK)
        .await?;
    Ok(format!("{}/password?token={token}", state.public_url))
}

#[derive(Deserialize)]
struct ChoosePassword {
    #[serde(default)]
    token: String,
    #[serde(flatten)]
    new: NewPassword,
}

fn password_form(token: &str, user: &User, errors: [Option<&'static str>; 2]) -> Html {
    own_form(
        "/password",
        "Save password",
        html! {
            input type="hidden" name="token" value=(token);
            // It tells password managers which account it is.
            input type="hidden" name="email" value=(user.email) autocomplete="username";
            (NewPassword::fields(errors))
        },
    )
}

async fn password_page(
    State(state): State<AppState>,
    Query(Link { token }): Query<Link>,
) -> Result<Response, WebError> {
    let Some(user) = state.db.password_link_user(&digest(&token)).await? else {
        let text =
            "This link has expired or was already used. Ask an administrator for another one.";
        let page = public_page(
            "Choose your password",
            Alert::new(text, Tone::Warning).to_html(),
        );
        return Ok((StatusCode::NOT_FOUND, page).into_response());
    };
    let content = html! { p { (user.email) } (password_form(&token, &user, [None; 2])) };
    Ok(public_page("Choose your password", Card::new(content).to_html()).into_response())
}

async fn choose_password(
    State(state): State<AppState>,
    client: ClientIp,
    Form(input): Form<ChoosePassword>,
) -> Result<Response, WebError> {
    let digest = digest(&input.token);
    let user = state
        .db
        .password_link_user(&digest)
        .await?
        .ok_or(WebError::NotFound)?;
    let errors = input.new.errors();
    if errors != [None; 2] {
        let form = password_form(&input.token, &user, errors);
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, form).into_response());
    }
    let hash = hash_password(input.new.password).await?;
    let user = state
        .db
        .use_password_link(&digest)
        .await?
        .ok_or(WebError::NotFound)?;
    state.db.set_password(user.id, &hash, None).await?;
    state.record(&user, "Chose a password with a link").await;
    state
        .limits
        .clear(&user.email.to_lowercase(), &client.key())
        .await;
    start_session(&state, &user, "/").await
}

#[derive(Deserialize)]
struct ChangePassword {
    #[serde(default)]
    current: String,
    #[serde(flatten)]
    new: NewPassword,
}

fn change_form(email: &str, current: Option<&str>, errors: [Option<&'static str>; 2]) -> Html {
    own_form(
        "/account",
        "Change password",
        html! {
            // For password managers, and so that the new password doesn't have it.
            input type="hidden" name="email" value=(email) autocomplete="username";
            (Field::new("current", "Current password").kind("password")
                .autocomplete("current-password").required().error(current))
            (NewPassword::fields(errors))
        },
    )
}

/// The other sessions of whoever is signed in.
fn others_view(count: usize) -> Html {
    let close = Hx::post("/account/sessions")
        .target("closest .others")
        .swap("outerHTML")
        .confirm("Close your other sessions? Whoever is using them will have to sign in again.");
    html! {
        div.others {
            @match count {
                0 => p { "You aren't signed in anywhere else." },
                1 => p { "You have another session open, on another device or browser." },
                _ => p { "You have " (count) " other sessions open, on other devices or browsers." },
            }
            @if count > 0 { (Button::new("Close the others").tone(Tone::Danger).hx(close)) }
        }
    }
}

/// Digest of the session a request belongs to. There is always one after [`require_login`].
fn this_session(headers: &HeaderMap) -> Result<Vec<u8>, WebError> {
    let token = SessionToken::from_headers(headers).ok_or(WebError::Forbidden)?;
    Ok(token.digest().to_vec())
}

async fn close_others(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    headers: HeaderMap,
) -> Result<Response, WebError> {
    let this = this_session(&headers)?;
    state.db.delete_other_sessions(user.id, &this).await?;
    state.record(&user, "Closed their other sessions").await;
    let toast = Actions::new().toast(Tone::Success, "Your other sessions were closed.");
    Ok((toast, others_view(0)).into_response())
}

async fn account_page(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    headers: HeaderMap,
) -> Result<Html, WebError> {
    let this = this_session(&headers)?;
    let others = state.db.count_other_sessions(user.id, &this).await?;
    Ok(state.site(&user).page(
        "Your account",
        "/account",
        html! {
            div.narrow {
                (Card::new(html! {
                    p { (user.name) br; (user.email) }
                    (Badge::new(user.role.label(), Tone::Primary))
                }))
                (Card::new(html! {
                    p { "Changing it closes your sessions on other devices." }
                    (change_form(&user.email, None, [None; 2]))
                }).title("Password"))
                @if state.outbox.is_some() { (Card::new(emails_form(&user)).title("Emails")) }
                (Card::new(others_view(others)).title("Other sessions"))
            }
        },
    ))
}

fn emails_form(user: &User) -> Html {
    let emails = user.emails;
    let mut group = CheckboxGroup::new("email", "Email me about").option(
        "changes",
        "Changes and comments in my requests",
        emails.changes,
    );
    // The others don't receive these.
    if user.role >= Role::Editor {
        group = group.option("new", "New requests", emails.new).option(
            "due",
            "Requests about to be due",
            emails.due,
        );
    }
    own_form("/account/emails", "Save", group.to_html())
}

async fn set_emails(
    State(state): State<AppState>,
    Extension(mut user): Extension<User>,
    Form(fields): Form<Vec<(String, String)>>,
) -> Result<Response, WebError> {
    let chosen = |what: &str| fields.iter().any(|(n, v)| n == "email" && v == what);
    user.emails.changes = chosen("changes");
    if user.role >= Role::Editor {
        user.emails.new = chosen("new");
        user.emails.due = chosen("due");
    }
    state.db.set_emails(user.id, user.emails).await?;
    let toast = Actions::new().toast(Tone::Success, "Your preference was saved.");
    Ok((toast, emails_form(&user)).into_response())
}

async fn change_password(
    State(state): State<AppState>,
    Extension(user): Extension<User>,
    headers: HeaderMap,
    Form(input): Form<ChangePassword>,
) -> Result<Response, WebError> {
    let failed = |status: StatusCode, current, errors| {
        Ok((status, change_form(&user.email, current, errors)).into_response())
    };
    let errors = input.new.errors();
    if errors != [None; 2] {
        return failed(StatusCode::UNPROCESSABLE_ENTITY, None, errors);
    }
    // Whoever finds a session open can't keep guessing the password.
    let key = user.id.to_string();
    if !state.limits.change.allow(&key).await? {
        return failed(StatusCode::TOO_MANY_REQUESTS, Some(TOO_MANY), errors);
    }
    let hash = state
        .db
        .find_login(&user.email)
        .await?
        .map(|(_, hash)| hash);
    if !verify_password(input.current, hash).await? {
        let error = Some("That is not your current password.");
        return failed(StatusCode::UNPROCESSABLE_ENTITY, error, errors);
    }
    state.limits.change.clear(&key).await;
    let hash = hash_password(input.new.password).await?;
    let session = SessionToken::from_headers(&headers).map(|token| token.digest());
    state
        .db
        .set_password(user.id, &hash, session.as_deref())
        .await?;
    state.record(&user, "Changed their password").await;
    let toast = Actions::new().toast(Tone::Success, "Your password was changed.");
    Ok((toast, change_form(&user.email, None, errors)).into_response())
}
