//! The pages to sign in and out, and the one of each account.

use super::{Account, Accounts, News, Verified, encode, is_local, no_store, second_step, store};
use crate::{
    Actions, ClientIp, Fields, FormTexts, HtmxRequest, Hx, WebError,
    auth::{SessionToken, hash_password, redirect, verify_password},
    components::{Alert, Button, Card, Field, HxForm, PasswordStrength, Tone},
    language::say,
};
use axum::{
    Extension, Form, Router,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use maud::{Html, ToHtml, html};

/// What the pages of [`Accounts`] say. Change the ones you want:
///
/// ```
/// use zingy::accounts::AccountTexts;
///
/// let texts = AccountTexts {
///     sign_in: "Log in".into(),
///     sign_out: "Log out".into(),
///     ..AccountTexts::default()
/// };
/// ```
#[derive(Clone, Debug)]
pub struct AccountTexts {
    pub sign_in: String,
    pub sign_out: String,
    pub name: String,
    pub email: String,
    pub password: String,
    /// The email or the password, without saying which one.
    pub wrong: String,
    pub too_many: String,
    /// Instead of the form to sign in, until the first account is created.
    pub no_accounts: String,
    /// Title of the page that creates the first one.
    pub first_account: String,
    pub create_account: String,
    /// Title of the page of the links.
    pub choose_password: String,
    pub save_password: String,
    pub old_link: String,
    /// Title of the page of each account.
    pub your_account: String,
    pub change_password: String,
    /// What else changing it does.
    pub change_closes: String,
    pub current_password: String,
    pub wrong_current: String,
    /// It is changed at the same time in another place.
    pub changed_meanwhile: String,
    pub new_password: String,
    pub repeat_password: String,
    pub no_match: String,
    pub password_changed: String,
    pub other_sessions: String,
    pub no_others: String,
    pub one_other: String,
    /// `{count}` is how many there are.
    pub many_others: String,
    pub close_others: String,
    pub close_question: String,
    pub others_closed: String,
    /// The link to the page for whoever has forgotten their password. It is only there, like the
    /// rest about emails, if they are sent.
    pub forgot: String,
    /// Title of that page.
    pub recover: String,
    pub recover_text: String,
    pub send_link: String,
    /// The same whether the email has an account or not: otherwise, anyone could find out.
    pub link_sent: String,
    pub invitation_subject: String,
    /// The email for whoever hasn't chosen a password yet. In it and in the other, as in their
    /// subjects, `{site}` is the name of the site and `{name}` the one of the person. `{link}` is
    /// the link, only in the email. An empty line separates the paragraphs.
    pub invitation: String,
    pub forgotten_subject: String,
    /// The email for whoever already has a password.
    pub forgotten: String,
    /// The email for whoever has just changed theirs. `{link}` is the page to ask for another.
    pub changed_subject: String,
    pub changed_email: String,
    /// The button of passwords, when it shows them and when it hides them.
    pub reveal: [String; 2],
    /// From the easiest to guess to the hardest.
    pub strength: [String; 4],
    pub form: FormTexts,
}

impl Default for AccountTexts {
    fn default() -> Self {
        Self {
            sign_in: say("Sign in", "Iniciar sesión").into(),
            sign_out: say("Sign out", "Cerrar sesión").into(),
            name: say("Name", "Nombre").into(),
            email: say("Email", "Correo").into(),
            password: say("Password", "Contraseña").into(),
            wrong: say(
                "Wrong email or password.",
                "Correo o contraseña incorrectos.",
            )
            .into(),
            too_many: say(
                "Too many attempts. Try again in 15 minutes.",
                "Demasiados intentos. Vuelve a intentarlo en 15 minutos.",
            )
            .into(),
            no_accounts: say(
                "There are no accounts yet. Open the setup link shown in the server's console.",
                "Todavía no hay cuentas. Abre el enlace que muestra la consola del servidor.",
            )
            .into(),
            first_account: say("Create the first account", "Crea la primera cuenta").into(),
            create_account: say("Create account", "Crear cuenta").into(),
            choose_password: say("Choose your password", "Elige tu contraseña").into(),
            save_password: say("Save password", "Guardar contraseña").into(),
            old_link: say(
                "This link has expired or was already used. Ask for another one.",
                "Este enlace venció o ya se usó. Pide otro.",
            )
            .into(),
            your_account: say("Your account", "Tu cuenta").into(),
            change_password: say("Change password", "Cambiar contraseña").into(),
            change_closes: say(
                "Changing it closes your sessions on other devices.",
                "Al cambiarla se cierran tus sesiones en otros dispositivos.",
            )
            .into(),
            current_password: say("Current password", "Contraseña actual").into(),
            wrong_current: say(
                "That is not your current password.",
                "Esa no es tu contraseña actual.",
            )
            .into(),
            changed_meanwhile: say(
                "Your password or your sessions have just changed in another place. Reload the \
                 page.",
                "Tu contraseña o tus sesiones acaban de cambiar en otro lugar. Recarga la página.",
            )
            .into(),
            new_password: say(
                "New password (12 characters or more)",
                "Nueva contraseña (12 caracteres o más)",
            )
            .into(),
            repeat_password: say("Repeat the password", "Repite la contraseña").into(),
            no_match: say(
                "The passwords don't match.",
                "Las contraseñas no coinciden.",
            )
            .into(),
            password_changed: say("Your password was changed.", "Se cambió tu contraseña.").into(),
            other_sessions: say("Other sessions", "Otras sesiones").into(),
            no_others: say(
                "You aren't signed in anywhere else.",
                "No tienes otras sesiones abiertas.",
            )
            .into(),
            one_other: say(
                "You have another session open, on another device or browser.",
                "Tienes otra sesión abierta, en otro dispositivo o navegador.",
            )
            .into(),
            many_others: say(
                "You have {count} other sessions open, on other devices or browsers.",
                "Tienes otras {count} sesiones abiertas, en otros dispositivos o navegadores.",
            )
            .into(),
            close_others: say("Close the others", "Cerrar las otras").into(),
            close_question: say(
                "Close your other sessions? Whoever is using them will have to sign in again.",
                "¿Cerrar tus otras sesiones? Quien las esté usando tendrá que volver a iniciar \
                 sesión.",
            )
            .into(),
            others_closed: say(
                "Your other sessions were closed.",
                "Se cerraron tus otras sesiones.",
            )
            .into(),
            forgot: say("Forgot your password?", "¿Olvidaste tu contraseña?").into(),
            recover: say("Recover your account", "Recupera tu cuenta").into(),
            recover_text: say(
                "Enter your email and we'll send you a link to choose a new password.",
                "Escribe tu correo y te enviaremos un enlace para elegir una nueva contraseña.",
            )
            .into(),
            send_link: say("Send the link", "Enviar el enlace").into(),
            link_sent: say(
                "If that email has an account, you'll receive a link in a few minutes. Look in \
                 the spam folder too.",
                "Si ese correo tiene una cuenta, recibirás un enlace en unos minutos. Mira \
                 también en la carpeta de spam.",
            )
            .into(),
            invitation_subject: say("Your account in {site}", "Tu cuenta en {site}").into(),
            invitation: say(
                "Hello, {name}:\n\n\
                 You have an account in {site}. To choose your password and sign in, open this \
                 link:\n\n\
                 {link}\n\n\
                 It works once, for 24 hours. If you weren't expecting it, ignore this email.",
                "Hola, {name}:\n\n\
                 Tienes una cuenta en {site}. Para elegir tu contraseña e iniciar sesión, abre \
                 este enlace:\n\n\
                 {link}\n\n\
                 Funciona una sola vez, durante 24 horas. Si no lo esperabas, ignora este correo.",
            )
            .into(),
            forgotten_subject: say(
                "Choose a new password in {site}",
                "Elige una nueva contraseña en {site}",
            )
            .into(),
            forgotten: say(
                "Hello, {name}:\n\n\
                 Someone has asked for a link to choose a new password for your account in \
                 {site}. To choose it, open this link:\n\n\
                 {link}\n\n\
                 It works once, for 24 hours. If you don't need it, ignore this email: your \
                 password is still the same.",
                "Hola, {name}:\n\n\
                 Alguien pidió un enlace para elegir una nueva contraseña para tu cuenta en \
                 {site}. Para elegirla, abre este enlace:\n\n\
                 {link}\n\n\
                 Funciona una sola vez, durante 24 horas. Si no lo necesitas, ignora este \
                 correo: tu contraseña sigue siendo la misma.",
            )
            .into(),
            changed_subject: say(
                "Your password was changed in {site}",
                "Se cambió tu contraseña en {site}",
            )
            .into(),
            changed_email: say(
                "Hello, {name}:\n\n\
                 The password of your account in {site} has just been changed, and the other \
                 sessions were closed.\n\n\
                 If it was you, there is nothing else to do. If it wasn't, tell whoever runs \
                 {site} at once, and choose another one here:\n\n\
                 {link}",
                "Hola, {name}:\n\n\
                 La contraseña de tu cuenta en {site} se acaba de cambiar, y las otras sesiones \
                 se cerraron.\n\n\
                 Si fuiste tú, no tienes que hacer nada más. Si no, avisa enseguida a quien \
                 administra {site}, y elige otra aquí:\n\n\
                 {link}",
            )
            .into(),
            reveal: [say("Show", "Mostrar").into(), say("Hide", "Ocultar").into()],
            strength: [
                say(
                    "Very easy to guess: try several words",
                    "Muy fácil de adivinar: prueba con varias palabras",
                )
                .into(),
                say(
                    "Easy to guess: add more words",
                    "Fácil de adivinar: agrega más palabras",
                )
                .into(),
                say("Hard to guess", "Difícil de adivinar").into(),
                say("Very hard to guess", "Muy difícil de adivinar").into(),
            ],
            form: FormTexts::default(),
        }
    }
}

/// What a form sends, or what follows `?` in an address.
pub(super) type Sent = Vec<(String, String)>;

pub(super) fn routes<S: Clone + Send + Sync + 'static>(accounts: &Accounts) -> Router<S> {
    let own = Router::new()
        .route("/account", get(account_page).post(change_password))
        .route("/account/sessions", post(close_others));
    let mut public = Router::new();
    if accounts.sends_emails() {
        public = public.route("/forgot", get(forgot_page).post(forgot));
    }
    if accounts.0.second_step.is_some() {
        public = public.merge(second_step::public_routes());
    }
    public
        .route("/login", get(login_page).post(login))
        .route("/logout", post(logout))
        .route("/setup", get(setup_page).post(setup))
        .route("/password", get(password_page).post(choose_password))
        // The links have a secret, and the forms what someone typed.
        .route_layer(axum::middleware::map_response(async |r: Response| {
            no_store(r)
        }))
        .merge(accounts.protect(own))
        .merge(second_step::own_routes(accounts))
        .with_state(accounts.clone())
}

/// Form that replaces itself with the answer.
pub(super) fn own_form(url: &str, save: &str, fields: &Fields) -> Html {
    let hx = Hx::post(url).target("this").swap("outerHTML");
    HxForm::new(hx, fields.to_html())
        .save_text(save)
        .without_cancel()
        .to_html()
}

pub(super) fn value(sent: &Sent, name: &str) -> String {
    let found = sent.iter().find(|(n, _)| n == name);
    found.map(|(_, value)| value.clone()).unwrap_or_default()
}

/// Tells password managers which account it is.
pub(super) fn whose(f: &mut Fields, email: &str) {
    f.html(html! { input type="hidden" name="email" value=(email) autocomplete="username"; });
}

impl Accounts {
    pub(super) fn said(&self) -> &AccountTexts {
        &self.0.texts
    }

    /// Page for people who haven't signed in: without the menu.
    pub(super) fn public_page(&self, title: &str, content: impl ToHtml) -> Html {
        let site = self.0.site.for_visitors();
        site.page(title, "", html! { div.narrow { (content) } })
    }

    pub(super) fn password(&self, name: &str, label: &str, autocomplete: &'static str) -> Field {
        let [show, hide] = &self.said().reveal;
        Field::new(name, label)
            .kind("password")
            .autocomplete(autocomplete)
            .required()
            .reveal_texts(show, hide)
    }

    /// The two fields for choosing a password.
    fn new_password(&self, f: &mut Fields) -> String {
        let texts = self.said();
        let field = self.password("password", &texts.new_password, "new-password");
        let password = f.add(field.min_length(12).max_length(128), "");
        let strength = PasswordStrength::new("password")
            // Each form has some of these.
            .avoid(["name", "email", "current"])
            .texts(texts.strength.clone());
        f.html(strength.to_html());
        let field = self.password("repeat", &texts.repeat_password, "new-password");
        if f.add(field, "") != password {
            f.error("repeat", &texts.no_match);
        }
        password
    }

    fn login_fields(&self, f: &mut Fields, next: &str) -> [String; 3] {
        let texts = self.said();
        f.texts(texts.form.clone());
        let next = f.hidden("next", next.to_owned());
        let email = Field::new("email", &texts.email)
            .kind("email")
            .autocomplete("username")
            .required();
        let email = f.add(email, "");
        let password = self.password("password", &texts.password, "current-password");
        [next, email, f.add(password, "")]
    }

    fn login_form(&self, fields: &Fields) -> Html {
        own_form("/login", &self.said().sign_in, fields)
    }

    /// The link to the page that sends another one, if there is.
    fn forgot_link(&self) -> Html {
        html! {
            @if self.sends_emails() {
                p { a href="/forgot" { (self.said().forgot) } }
            }
        }
    }

    fn forgot_fields(&self, f: &mut Fields) -> String {
        let texts = self.said();
        f.texts(texts.form.clone());
        f.html(html! { p { (texts.recover_text) } });
        let email = Field::new("email", &texts.email)
            .kind("email")
            .autocomplete("username")
            .required();
        f.add(email, "")
    }

    fn forgot_form(&self, fields: &Fields) -> Html {
        own_form("/forgot", &self.said().send_link, fields)
    }

    fn setup_fields(&self, f: &mut Fields, token: &str) -> [String; 4] {
        let texts = self.said();
        f.texts(texts.form.clone());
        let token = f.hidden("token", token.to_owned());
        let name = Field::new("name", &texts.name)
            .autocomplete("name")
            .max_length(80)
            .required();
        let name = f.add(name, "");
        let email = Field::new("email", &texts.email)
            .kind("email")
            .autocomplete("username")
            .required();
        [token, name, f.add(email, ""), self.new_password(f)]
    }

    fn setup_form(&self, fields: &Fields) -> Html {
        own_form("/setup", &self.said().create_account, fields)
    }

    fn password_fields(&self, f: &mut Fields, token: &str, account: &Account) -> String {
        f.texts(self.said().form.clone());
        f.hidden("token", token.to_owned());
        whose(f, &account.email);
        self.new_password(f)
    }

    fn password_form(&self, fields: &Fields) -> Html {
        own_form("/password", &self.said().save_password, fields)
    }

    fn change_fields(&self, f: &mut Fields, account: &Account) -> [String; 2] {
        let texts = self.said();
        f.texts(texts.form.clone());
        // Also so that the new password doesn't have it.
        whose(f, &account.email);
        let current = self.password("current", &texts.current_password, "current-password");
        [f.add(current, ""), self.new_password(f)]
    }

    fn change_form(&self, fields: &Fields) -> Html {
        own_form("/account", &self.said().change_password, fields)
    }

    fn others_view(&self, count: usize) -> Html {
        let texts = self.said();
        let close = Hx::post("/account/sessions")
            .target("closest .others")
            .swap("outerHTML")
            .confirm(&texts.close_question);
        html! {
            div.others {
                p {
                    @match count {
                        0 => (texts.no_others),
                        1 => (texts.one_other),
                        _ => (texts.many_others.replace("{count}", &count.to_string())),
                    }
                }
                @if count > 0 {
                    (Button::new(&texts.close_others).tone(Tone::Danger).hx(close))
                }
            }
        }
    }

    fn old_link(&self) -> Response {
        let texts = self.said();
        let alert = Alert::new(&texts.old_link, Tone::Warning);
        let content = html! { (alert) (self.forgot_link()) };
        let page = self.public_page(&texts.choose_password, content);
        (StatusCode::NOT_FOUND, page).into_response()
    }

    /// Opens a session and goes to that page. `None` if the account has just changed.
    pub(super) async fn enter(
        &self,
        headers: &HeaderMap,
        account: &Account,
        next: &str,
        verified: Verified,
    ) -> Result<Option<Response>, WebError> {
        let cookie = match self.open_session(account, verified).await {
            Ok(cookie) => cookie,
            Err(WebError::Forbidden) => return Ok(None),
            Err(error) => return Err(error),
        };
        // The browser forgets the one it had, so nobody could close it.
        if let Some(old) = SessionToken::from_headers(headers)
            && let Err(error) =
                store::delete_session(&self.0.db, &super::as_text(&old.digest())).await
        {
            tracing::warn!("the previous session can't be closed: {error}");
        }
        let next = if is_local(next) { next } else { "/" };
        let cookie = [(header::SET_COOKIE, cookie)];
        let response = (cookie, Extension(account.actor()), redirect(headers, next));
        Ok(Some(response.into_response()))
    }
}

async fn login_page(
    State(accounts): State<Accounts>,
    Query(asked): Query<Sent>,
) -> Result<Html, WebError> {
    let texts = accounts.said();
    if !store::any(&accounts.0.db).await? {
        let alert = Alert::new(&texts.no_accounts, Tone::Warning);
        return Ok(accounts.public_page(&texts.sign_in, alert));
    }
    let next = value(&asked, "next");
    let fields = Fields::new(|f| accounts.login_fields(f, &next));
    let content = html! { (accounts.login_form(&fields)) (accounts.forgot_link()) };
    Ok(accounts.public_page(&texts.sign_in, Card::new(content)))
}

async fn login(
    State(accounts): State<Accounts>,
    client: ClientIp,
    headers: HeaderMap,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let texts = accounts.said();
    let read = Fields::read(sent, |f| accounts.login_fields(f, ""));
    let ([next, email, password], mut fields) = match read {
        Ok(read) => read,
        Err(fields) => return Ok((fields.status(), accounts.login_form(&fields)).into_response()),
    };
    let mut failed = |status: StatusCode, text: &str| {
        fields.alert(Alert::new(text, Tone::Danger));
        Ok((status, accounts.login_form(&fields)).into_response())
    };
    let (key, address, limits) = (email.to_lowercase(), client.key(), &accounts.0.limits);
    if !limits.allow(&key, &address).await? {
        tracing::warn!("sign-in blocked from {address}: too many attempts");
        return failed(StatusCode::TOO_MANY_REQUESTS, &texts.too_many);
    }
    let (account, hash) = store::find(&accounts.0.db, &email).await?.unzip();
    // Not what was typed: some people write their password in the wrong field.
    let who = account
        .as_ref()
        .map_or("unknown account".into(), |a| a.actor().0);
    let correct = verify_password(password, hash.filter(|h| !h.is_empty())).await?;
    if let Some(account) = account.filter(|account| correct && account.active)
        && let Some(entered) = accounts.admit(&headers, &account, &next).await?
    {
        limits.clear(&key, &address).await;
        return Ok(entered);
    }
    tracing::warn!("sign-in failed from {address}: {who}");
    failed(StatusCode::UNPROCESSABLE_ENTITY, &texts.wrong)
}

async fn logout(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
) -> Result<Response, WebError> {
    if let Some(token) = SessionToken::from_headers(&headers) {
        store::delete_session(&accounts.0.db, &super::as_text(&token.digest())).await?;
    }
    let clear = [(header::SET_COOKIE, SessionToken::clear_cookie())];
    Ok((clear, redirect(&headers, "/login")).into_response())
}

async fn forgot_page(State(accounts): State<Accounts>) -> Html {
    let fields = Fields::new(|f| accounts.forgot_fields(f));
    let form = Card::new(accounts.forgot_form(&fields));
    accounts.public_page(&accounts.said().recover, form)
}

/// It never looks for the account: neither the answer nor its time can say whether there is one.
async fn forgot(
    State(accounts): State<Accounts>,
    client: ClientIp,
    HtmxRequest(htmx): HtmxRequest,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let texts = accounts.said();
    let answer = |status: StatusCode, content: Html| {
        if htmx {
            return (status, content).into_response();
        }
        let page = accounts.public_page(&texts.recover, Card::new(content));
        (status, page).into_response()
    };
    let (email, mut fields) = match Fields::read(sent, |f| accounts.forgot_fields(f)) {
        Ok(read) => read,
        Err(fields) => return Ok(answer(fields.status(), accounts.forgot_form(&fields))),
    };
    let (address, limits) = (client.key(), &accounts.0.limits);
    if !limits.forgot.allow(&address).await? {
        tracing::warn!("links to choose a password blocked for {address}: too many attempts");
        fields.alert(Alert::new(&texts.too_many, Tone::Danger));
        let form = accounts.forgot_form(&fields);
        return Ok(answer(StatusCode::TOO_MANY_REQUESTS, form));
    }
    // With too many for one email, the answer is the same: someone else may have asked for them.
    let key = email.to_lowercase();
    if limits.forgot_email.allow(&key).await? {
        let emails = accounts.0.emails.as_ref().ok_or(WebError::NotFound)?;
        if let Err(error) = emails.add(email.into()).await {
            // Nothing will be sent, so the next time can't say that it was.
            limits.forgot_email.clear(&key).await;
            return Err(error);
        }
    }
    let sent = Alert::new(&texts.link_sent, Tone::Success);
    Ok(answer(StatusCode::OK, sent.to_html()))
}

/// The page only exists for whoever has the link, until the first account is created.
async fn check_setup(accounts: &Accounts, token: &str) -> Result<(), WebError> {
    if store::is_setup(&accounts.0.db, &super::hex(token)).await? {
        Ok(())
    } else {
        Err(WebError::NotFound)
    }
}

async fn setup_page(
    State(accounts): State<Accounts>,
    Query(asked): Query<Sent>,
) -> Result<Html, WebError> {
    let token = value(&asked, "token");
    check_setup(&accounts, &token).await?;
    let fields = Fields::new(|f| accounts.setup_fields(f, &token));
    let form = Card::new(accounts.setup_form(&fields));
    Ok(accounts.public_page(&accounts.said().first_account, form))
}

async fn setup(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    check_setup(&accounts, &value(&sent, "token")).await?;
    let read = Fields::read(sent, |f| accounts.setup_fields(f, ""));
    let [token, name, email, password] = match read {
        Ok((values, _)) => values,
        Err(fields) => return Ok((fields.status(), accounts.setup_form(&fields)).into_response()),
    };
    let account = accounts
        .create_first(&token, [&name, &email], password)
        .await?
        .ok_or(WebError::NotFound)?;
    tracing::info!("{} is the first account", account.actor().0);
    let entered = accounts.admit(&headers, &account, "/").await?;
    entered.ok_or(WebError::NotFound)
}

async fn password_page(
    State(accounts): State<Accounts>,
    Query(asked): Query<Sent>,
) -> Result<Response, WebError> {
    let token = value(&asked, "token");
    let account = store::link_account(&accounts.0.db, &super::hex(&token)).await?;
    let Some(account) = account else {
        return Ok(accounts.old_link());
    };
    let fields = Fields::new(|f| accounts.password_fields(f, &token, &account));
    let content = html! { p { (account.email) } (accounts.password_form(&fields)) };
    let title = &accounts.said().choose_password;
    let page = accounts.public_page(title, Card::new(content));
    Ok(page.into_response())
}

async fn choose_password(
    State(accounts): State<Accounts>,
    client: ClientIp,
    headers: HeaderMap,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let db = &accounts.0.db;
    let token = value(&sent, "token");
    let digest = super::hex(&token);
    // It has expired with the page open: its page says so.
    let old = || redirect(&headers, &format!("/password?token={}", encode(&token)));
    let Some(account) = store::link_account(db, &digest).await? else {
        return Ok(old());
    };
    let read = Fields::read(sent, |f| accounts.password_fields(f, "", &account));
    let password = match read {
        Ok((password, _)) => password,
        Err(fields) => {
            return Ok((fields.status(), accounts.password_form(&fields)).into_response());
        }
    };
    let hash = hash_password(password).await?;
    let before = store::find(db, &account.email).await?;
    let had_one = before.is_some_and(|(_, hash)| !hash.is_empty());
    let Some(account) = store::set_password(db, &account, &hash, Some(&digest)).await? else {
        return Ok(old());
    };
    tracing::info!("{} chose a password with a link", account.actor().0);
    if had_one {
        accounts.tell(account.id, News::Password).await;
    }
    let limits = &accounts.0.limits;
    limits
        .clear(&account.email.to_lowercase(), &client.key())
        .await;
    let entered = accounts.admit(&headers, &account, "/").await?;
    Ok(entered.unwrap_or_else(old))
}

/// Digest of the session of a request. There is always one in the pages of an account.
fn this_session(headers: &HeaderMap) -> Result<String, WebError> {
    let token = SessionToken::from_headers(headers).ok_or(WebError::Forbidden)?;
    Ok(super::as_text(&token.digest()))
}

async fn account_page(
    State(accounts): State<Accounts>,
    account: Account,
    headers: HeaderMap,
) -> Result<Html, WebError> {
    let this = this_session(&headers)?;
    let others = store::count_others(&accounts.0.db, account.id, &this).await?;
    let step = accounts.step_card(&account).await?;
    let fields = Fields::new(|f| accounts.change_fields(f, &account));
    let texts = accounts.said();
    let content = html! {
        div.narrow {
            (Card::new(html! { p { (account.name) br; (account.email) } }))
            (Card::new(html! {
                p { (texts.change_closes) }
                (accounts.change_form(&fields))
            }).title(&texts.password))
            (step)
            (Card::new(accounts.others_view(others)).title(&texts.other_sessions))
        }
    };
    let site = accounts.site(&account);
    Ok(site.page(&texts.your_account, "/account", content))
}

/// The cookie of a new session for this browser, after closing all of them.
pub(super) async fn again(
    accounts: &Accounts,
    account: &Account,
    verified: Verified,
) -> Result<[(header::HeaderName, HeaderValue); 1], WebError> {
    let cookie = accounts.open_session(account, verified).await?;
    Ok([(header::SET_COOKIE, cookie)])
}

async fn close_others(
    State(accounts): State<Accounts>,
    account: Account,
    Extension(verified): Extension<Verified>,
) -> Result<Response, WebError> {
    let closed = store::close_sessions(&accounts.0.db, &account).await?;
    let account = closed.ok_or(WebError::Forbidden)?;
    tracing::info!("{} closed their other sessions", account.actor().0);
    let cookie = again(&accounts, &account, verified).await?;
    let toast = Actions::new().toast(Tone::Success, &accounts.said().others_closed);
    Ok((cookie, toast, accounts.others_view(0)).into_response())
}

pub(super) async fn is_password(
    accounts: &Accounts,
    account: &Account,
    password: String,
) -> Result<bool, WebError> {
    let found = store::find(&accounts.0.db, &account.email).await?;
    let hash = found.map(|(_, hash)| hash).filter(|hash| !hash.is_empty());
    verify_password(password, hash).await
}

async fn change_password(
    State(accounts): State<Accounts>,
    account: Account,
    Extension(verified): Extension<Verified>,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let (db, texts) = (&accounts.0.db, accounts.said());
    let read = Fields::read(sent, |f| accounts.change_fields(f, &account));
    let ([current, password], mut fields) = match read {
        Ok(read) => read,
        Err(fields) => return Ok((fields.status(), accounts.change_form(&fields)).into_response()),
    };
    let mut failed = |status: StatusCode, text: &str| {
        fields.error("current", text);
        Ok((status, accounts.change_form(&fields)).into_response())
    };
    // Whoever finds a session open can't keep guessing the password.
    let (key, limit) = (account.id.to_string(), &accounts.0.limits.change);
    if !limit.allow(&key).await? {
        return failed(StatusCode::TOO_MANY_REQUESTS, &texts.too_many);
    }
    if !is_password(&accounts, &account, current).await? {
        return failed(StatusCode::UNPROCESSABLE_ENTITY, &texts.wrong_current);
    }
    let hash = hash_password(password).await?;
    let Some(account) = store::set_password(db, &account, &hash, None).await? else {
        return failed(StatusCode::UNPROCESSABLE_ENTITY, &texts.changed_meanwhile);
    };
    limit.clear(&key).await;
    tracing::info!("{} changed their password", account.actor().0);
    accounts.tell(account.id, News::Password).await;
    let cookie = again(&accounts, &account, verified).await?;
    let toast = Actions::new().toast(Tone::Success, &texts.password_changed);
    let fields = Fields::new(|f| accounts.change_fields(f, &account));
    Ok((cookie, toast, accounts.change_form(&fields)).into_response())
}
