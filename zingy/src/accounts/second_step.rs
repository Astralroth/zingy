//! The second step to sign in: the code of an authenticator app. See [`SecondStep`].

pub(super) mod store;
#[cfg(test)]
mod tests;
mod totp;

use super::{
    Account, Accounts, News, Session, Verified, go_on, hex, is_local, login_url, no_store,
    pages::{Sent, again, is_password, own_form, value, whose},
    with_next,
};
use crate::{
    ClientIp, Fields, Hx, WebError,
    auth::{cookie, random_token, redirect, set_cookie},
    components::{Alert, Button, Card, CodeBlock, CodeField, CopyText, Field, RadioGroup, Tone},
    language::say,
};
use axum::{
    Extension, Form, Router,
    extract::{Query, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use maud::{Html, ToHtml, html};
use std::time::Duration;
use totp::{Key, Secret};

/// Where each person sets theirs up.
pub(super) const PAGE: &str = "/account/second-step";

/// How long someone has to write the code after the password.
const WAIT: Duration = Duration::from_secs(10 * 60);

// Apart from the one of the sessions: nothing takes it for one.
const COOKIE: &str = "__Host-sign-in";

const RECOVERY_CODES: usize = 10;

/// After the password, a code of an authenticator app, such as the ones of Google, Microsoft or
/// many password managers. Give it to [`Accounts::second_step`].
///
/// Each person sets it up in the page of their account, and receives ten recovery codes for when
/// they don't have the app. After the right password there is no session until they write a code,
/// for which they have 10 minutes. [`Accounts::password_link`] and `/forgot` change the password,
/// and ask for the code too.
///
/// # When it is required
///
/// Whoever has one of those roles and no second step is taken to set it up before opening
/// anything else, also if their session was already open, or if their role has just changed.
/// Until then, their password is enough to do it: tell them soon.
///
/// The sessions of [`Accounts::start_session`] are left out, so your tests don't need codes.
///
/// # What closes sessions
///
/// Setting it up or turning it off closes the other sessions of that person. With the emails of
/// `Accounts::emails`, they are also told by email, in case it wasn't them. When the application
/// begins to use this, the ones that were open stay open, except for the required roles.
///
/// # If someone loses the app
///
/// They have their recovery codes. Without them either, make sure that it is them, not only with
/// an email, and call [`Accounts::remove_second_step`].
///
/// # What is kept, and what if someone steals the database
///
/// Of passwords, sessions and recovery codes there is only a digest. But to check a code the
/// server needs the same secret that the app has, so it has to be able to read it. Whoever copies
/// the database, or a backup of it, can write the codes of everybody: then the only thing left is
/// their password. With [`Self::key`], the secrets are encrypted, and the database isn't enough.
///
/// # Its limits
///
/// Each code works once, and also during the 30 seconds before and after its own. Each account
/// can try 10 from each address every 15 minutes, and 30 codes of the app in total every hour, in
/// each copy of the application or, with [`Accounts::share_limits`], in all of them together. Only whoever knows the password gets that far. If somebody uses
/// them all up, the owner can still enter with a recovery code.
///
/// It doesn't protect from a false page that asks for the password and the code, and uses both at
/// once.
#[derive(Clone)]
pub struct SecondStep {
    roles: Vec<String>,
    key: Option<String>,
    texts: SecondStepTexts,
}

impl SecondStep {
    /// For whoever wants it.
    pub fn optional() -> Self {
        Self {
            roles: Vec::new(),
            key: None,
            texts: SecondStepTexts::default(),
        }
    }

    /// These roles need it, and the others can have it.
    pub fn required(roles: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            roles: roles.into_iter().map(Into::into).collect(),
            ..Self::optional()
        }
    }

    /// Encrypts what is kept, with XChaCha20-Poly1305. The key is a random text of 32 characters
    /// or more, such as the one that `openssl rand -hex 32` writes. Keep it out of the database,
    /// of its backups and of your code, such as in a variable of the environment.
    ///
    /// Without it, or with another one, the codes of the apps can't be checked: only the recovery
    /// ones work. So don't lose it, and don't change it. What was kept before having a key is
    /// encrypted the next time that each person uses their app.
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// What its pages say, in words of your own. To change only the language, there is
    /// [`set_language`](crate::set_language).
    pub fn texts(mut self, texts: SecondStepTexts) -> Self {
        self.texts = texts;
        self
    }

    pub(super) fn own_texts(&self) -> &SecondStepTexts {
        &self.texts
    }

    pub(super) fn check(&self) -> Result<(), WebError> {
        match &self.key {
            Some(key) if key.trim().len() < 32 => Err(WebError::Internal(
                "the key of `SecondStep::key` needs 32 characters or more".into(),
            )),
            _ => Ok(()),
        }
    }

    fn cipher(&self) -> Key {
        Key::new(self.key.as_deref())
    }
}

/// What the pages and the emails of the [`SecondStep`] say. The rest comes from
/// [`AccountTexts`](super::AccountTexts).
///
/// In the emails, `{site}` is the name of the application, `{name}` the one of the person and
/// `{link}` the page to choose another password. Paragraphs are separated by an empty line.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SecondStepTexts {
    /// Title of its part in the page of the account, and of its own page.
    pub title: String,
    /// In the page of the account, for whoever doesn't have it.
    pub about: String,
    pub set_up: String,
    /// For whoever has it.
    pub is_on: String,
    /// `{count}` is how many recovery codes are left.
    pub codes_left: String,
    pub change: String,
    /// Instead of the form, for an account without a password.
    pub no_password: String,
    /// Above the form, for the roles that need it.
    pub required: String,
    pub scan: String,
    /// What the picture is, for screen readers.
    pub picture: String,
    pub same_device: String,
    pub type_key: String,
    pub code: String,
    pub turn_on: String,
    pub turned_on: String,
    /// Title of the recovery codes.
    pub codes: String,
    pub codes_text: String,
    pub go_on: String,
    /// The question of the form of whoever has it, and its two answers.
    pub what: String,
    pub new_codes: String,
    pub turn_off: String,
    pub any_code: String,
    pub confirm: String,
    pub codes_replaced: String,
    pub turned_off: String,
    /// Title of the page after the password.
    pub enter_code: String,
    pub enter_text: String,
    pub use_recovery: String,
    pub recovery_code: String,
    pub use_app: String,
    pub wrong_code: String,
    pub wrong_recovery: String,
    /// Too many from many addresses.
    pub too_many: String,
    pub expired: String,
    /// The emails that tell someone what has happened to theirs.
    pub on_subject: String,
    pub on_email: String,
    pub off_subject: String,
    pub off_email: String,
    /// The one of [`Accounts::remove_second_step`].
    pub removed_subject: String,
    pub removed_email: String,
    /// Someone has signed in with a recovery code.
    pub recovery_subject: String,
    pub recovery_email: String,
}

impl Default for SecondStepTexts {
    fn default() -> Self {
        Self {
            title: say("Second step", "Segundo paso").into(),
            about: say(
                "Besides your password, ask for a code of an app on your phone each time \
                 you sign in. Then your password alone is no use to anyone else.",
                "Además de tu contraseña, pide un código de una aplicación de tu teléfono \
                 cada vez que inicies sesión. Así tu contraseña sola no le sirve a nadie \
                 más.",
            )
            .into(),
            set_up: say("Set it up", "Configurar").into(),
            is_on: say(
                "It is on: to sign in, you need a code of your app.",
                "Está activado: para iniciar sesión necesitas un código de tu aplicación.",
            )
            .into(),
            codes_left: say(
                "Recovery codes left: {count}.",
                "Códigos de recuperación que te quedan: {count}.",
            )
            .into(),
            change: say("Change it", "Cambiar").into(),
            no_password: say(
                "Your account has no password here, so there is no second step to add.",
                "Tu cuenta no tiene contraseña aquí, así que no hay un segundo paso que \
                 agregar.",
            )
            .into(),
            required: say(
                "Your account needs a second step to sign in. Set it up to go on.",
                "Tu cuenta necesita un segundo paso para iniciar sesión. Configúralo para \
                 continuar.",
            )
            .into(),
            scan: say(
                "Scan this picture with an authenticator app on your phone.",
                "Escanea esta imagen con una aplicación de autenticación en tu teléfono.",
            )
            .into(),
            picture: say("QR code for the app", "Código QR para la aplicación").into(),
            same_device: say(
                "Open the app on this device",
                "Abrir la aplicación en este dispositivo",
            )
            .into(),
            type_key: say(
                "Or type this key in the app:",
                "O escribe esta clave en la aplicación:",
            )
            .into(),
            code: say("Code shown by the app", "Código que muestra la aplicación").into(),
            turn_on: say("Turn it on", "Activar").into(),
            turned_on: say(
                "The second step is on. Your other sessions were closed.",
                "El segundo paso está activado. Tus otras sesiones se cerraron.",
            )
            .into(),
            codes: say("Your recovery codes", "Tus códigos de recuperación").into(),
            codes_text: say(
                "Keep them somewhere safe, away from your phone. If you lose the app, each \
                 one lets you sign in once. They won't be shown again.",
                "Guárdalos en un lugar seguro, lejos de tu teléfono. Si pierdes la \
                 aplicación, cada uno te permite iniciar sesión una vez. No se volverán a \
                 mostrar.",
            )
            .into(),
            go_on: say("I have kept them", "Ya los guardé").into(),
            what: say("What do you want to do?", "¿Qué quieres hacer?").into(),
            new_codes: say(
                "Get new recovery codes. The old ones will stop working",
                "Obtener nuevos códigos de recuperación. Los anteriores dejarán de funcionar",
            )
            .into(),
            turn_off: say(
                "Turn off the second step, such as to use another phone",
                "Desactivar el segundo paso, por ejemplo para usar otro teléfono",
            )
            .into(),
            any_code: say(
                "Code of the app, or a recovery code",
                "Código de la aplicación, o uno de recuperación",
            )
            .into(),
            confirm: say("Confirm", "Confirmar").into(),
            codes_replaced: say(
                "The previous recovery codes no longer work.",
                "Los códigos de recuperación anteriores ya no funcionan.",
            )
            .into(),
            turned_off: say(
                "The second step is off. Your other sessions were closed.",
                "El segundo paso está desactivado. Tus otras sesiones se cerraron.",
            )
            .into(),
            enter_code: say("Enter the code", "Escribe el código").into(),
            enter_text: say(
                "Open your authenticator app and copy its code.",
                "Abre tu aplicación de autenticación y copia su código.",
            )
            .into(),
            use_recovery: say("Use a recovery code", "Usar un código de recuperación").into(),
            recovery_code: say("Recovery code", "Código de recuperación").into(),
            use_app: say("Use the app", "Usar la aplicación").into(),
            wrong_code: say(
                "That code is wrong or was already used. Wait for the app to show the next \
                 one. If none works, check that your phone sets its time automatically.",
                "Ese código es incorrecto o ya se usó. Espera a que la aplicación muestre \
                 el siguiente. Si ninguno funciona, revisa que tu teléfono ajuste la hora \
                 automáticamente.",
            )
            .into(),
            wrong_recovery: say(
                "That recovery code is wrong or was already used.",
                "Ese código de recuperación es incorrecto o ya se usó.",
            )
            .into(),
            too_many: say(
                "Too many wrong codes for your account. Use a recovery code, or try again \
                 in an hour.",
                "Demasiados códigos incorrectos para tu cuenta. Usa un código de \
                 recuperación, o vuelve a intentarlo en una hora.",
            )
            .into(),
            expired: say(
                "It took too long, or your account has just changed. Sign in again.",
                "Pasó demasiado tiempo, o tu cuenta acaba de cambiar. Vuelve a iniciar \
                 sesión.",
            )
            .into(),
            on_subject: say(
                "The second step is on in {site}",
                "El segundo paso está activado en {site}",
            )
            .into(),
            on_email: say(
                "Hello, {name}:\n\nThe second step of your account in {site} has just been \
                 turned on. From now on, signing in asks for a code of your app.\n\nIf it was \
                 you, there is nothing else to do. If it wasn't, someone knows your password: \
                 tell whoever runs {site} at once, and choose another one here:\n\n{link}",
                "Hola, {name}:\n\nEl segundo paso de tu cuenta en {site} se acaba de activar. \
                 Desde ahora, al iniciar sesión se pide un código de tu aplicación.\n\nSi fuiste \
                 tú, no tienes que hacer nada más. Si no, alguien sabe tu contraseña: avisa \
                 enseguida a quien administra {site}, y elige otra aquí:\n\n{link}",
            )
            .into(),
            off_subject: say(
                "The second step is off in {site}",
                "El segundo paso está desactivado en {site}",
            )
            .into(),
            off_email: say(
                "Hello, {name}:\n\nThe second step of your account in {site} has just been \
                 turned off. Now your password is enough to sign in.\n\nIf it was you, there \
                 is nothing else to do. If it wasn't, someone knows your password: choose \
                 another one here, and set up the second step again:\n\n{link}",
                "Hola, {name}:\n\nEl segundo paso de tu cuenta en {site} se acaba de \
                 desactivar. Ahora basta tu contraseña para iniciar sesión.\n\nSi fuiste tú, no \
                 tienes que hacer nada más. Si no, alguien sabe tu contraseña: elige otra aquí, \
                 y vuelve a configurar el segundo paso:\n\n{link}",
            )
            .into(),
            removed_subject: say(
                "The second step was removed in {site}",
                "Se quitó el segundo paso en {site}",
            )
            .into(),
            removed_email: say(
                "Hello, {name}:\n\nWhoever runs {site} has removed the second step of your \
                 account. Now your password is enough to sign in. Set it up again as soon as \
                 you can, in the page of your account.\n\nIf you didn't ask for it, tell them \
                 at once, and choose another password here:\n\n{link}",
                "Hola, {name}:\n\nQuien administra {site} quitó el segundo paso de tu cuenta. \
                 Ahora basta tu contraseña para iniciar sesión. Vuelve a configurarlo cuanto \
                 antes, en la página de tu cuenta.\n\nSi no lo pediste, avísale enseguida, y \
                 elige otra contraseña aquí:\n\n{link}",
            )
            .into(),
            recovery_subject: say(
                "A recovery code was used in {site}",
                "Se usó un código de recuperación en {site}",
            )
            .into(),
            recovery_email: say(
                "Hello, {name}:\n\nSomeone has just signed in to your account in {site} with \
                 your password and one of your recovery codes, which no longer works.\n\nIf it \
                 was you, there is nothing else to do. If it wasn't, they have both: tell \
                 whoever runs {site} at once, and choose another password here:\n\n{link}",
                "Hola, {name}:\n\nAlguien acaba de iniciar sesión en tu cuenta de {site} con tu \
                 contraseña y uno de tus códigos de recuperación, que ya no funciona.\n\nSi \
                 fuiste tú, no tienes que hacer nada más. Si no, tiene ambas cosas: avisa \
                 enseguida a quien administra {site}, y elige otra contraseña aquí:\n\n{link}",
            )
            .into(),
        }
    }
}

/// What someone writes when they are asked for a code.
enum Code {
    App(String),
    Recovery(String),
}

impl Code {
    /// With spaces, hyphens or small letters, it is the same one.
    fn read(text: &str) -> Self {
        let letters = text.chars().filter(|c| !c.is_whitespace() && *c != '-');
        let text = letters.collect::<String>().to_ascii_uppercase();
        if text.bytes().all(|b| b.is_ascii_digit()) {
            Self::App(text)
        } else {
            Self::Recovery(text)
        }
    }
}

/// What is kept of a recovery code. They have 80 random bits: a plain digest is enough.
fn recovery_digest(account: i64, code: &str) -> String {
    hex(&format!("{account} {code}"))
}

/// New recovery codes, to show them, and what is kept of them.
fn recovery_codes(account: i64) -> Result<(String, Vec<String>), WebError> {
    let (mut shown, mut digests) = (Vec::new(), Vec::new());
    for _ in 0..RECOVERY_CODES {
        let code = totp::base32(&totp::random::<10>()?);
        digests.push(recovery_digest(account, &code));
        shown.push(in_groups(&code, "-"));
    }
    Ok((shown.join("\n"), digests))
}

fn in_groups(text: &str, between: &str) -> String {
    let letters: Vec<_> = text.chars().collect();
    let groups: Vec<String> = letters
        .chunks(4)
        .map(|group| group.iter().collect())
        .collect();
    groups.join(between)
}

/// The page after the password.
pub(super) fn public_routes() -> Router<Accounts> {
    Router::new().route("/login/code", get(code_page).post(enter_code))
}

/// The ones of each account, also for whoever still has to set it up.
pub(super) fn own_routes(accounts: &Accounts) -> Router<Accounts> {
    if accounts.0.second_step.is_none() {
        return Router::new();
    }
    Router::new()
        .route(PAGE, get(step_page).post(turn_on))
        .route("/account/second-step/change", post(change))
        .route_layer(middleware::from_fn_with_state(accounts.clone(), require))
}

/// Like the one of the accounts, without asking for the second step.
async fn require(
    State(accounts): State<Accounts>,
    request: Request,
    next: Next,
) -> Result<Response, WebError> {
    let Some(session) = accounts.find_session(request.headers()).await? else {
        let url = login_url(&request);
        return Ok(no_store(redirect(request.headers(), &url)));
    };
    Ok(go_on(session, request, next).await)
}

impl Accounts {
    fn step(&self) -> Result<&SecondStep, WebError> {
        self.0.second_step.as_ref().ok_or(WebError::NotFound)
    }

    /// Whether whoever has this session can't do anything else before setting it up.
    pub(super) fn must_set_up(&self, session: &Session) -> bool {
        self.requires_step(&session.account, session.verified)
    }

    fn requires_step(&self, account: &Account, Verified(verified): Verified) -> bool {
        let step = self.0.second_step.as_ref();
        !verified && step.is_some_and(|step| step.roles.contains(&account.role))
    }

    /// What comes after the right password, or a link to change it: a session or, with a second
    /// step, the page that asks for the code. `None` if the account has just changed.
    pub(super) async fn admit(
        &self,
        headers: &HeaderMap,
        account: &Account,
        next: &str,
    ) -> Result<Option<Response>, WebError> {
        let db = &self.0.db;
        if self.0.second_step.is_none() || store::find(db, account.id).await?.is_none() {
            return self.enter(headers, account, next, Verified(false)).await;
        }
        let token = random_token()?;
        if !store::begin(db, &hex(&token), account, WAIT).await? {
            return Ok(None);
        }
        let cookie = [(
            header::SET_COOKIE,
            set_cookie(COOKIE, &token, WAIT.as_secs()),
        )];
        let page = redirect(headers, &with_next("/login/code", next));
        Ok(Some((cookie, page).into_response()))
    }

    /// Whether this browser is waiting to write a code, and of whom.
    async fn waiting(&self, headers: &HeaderMap) -> Result<Option<(Account, String)>, WebError> {
        let Some(token) = cookie(headers, COOKIE) else {
            return Ok(None);
        };
        let digest = hex(token);
        let account = store::waiting(&self.0.db, &digest).await?;
        Ok(account.map(|account| (account, digest)))
    }

    /// Checks a code and uses it up. What it says if it isn't right is for the person.
    async fn use_code(
        &self,
        account: &Account,
        address: &str,
        code: &Code,
    ) -> Result<Result<(), (StatusCode, &str)>, WebError> {
        let (step, limits, db) = (self.step()?, &self.0.limits, &self.0.db);
        let (who, id) = (account.actor().0, account.id);
        let key = format!("{id} {address}");
        // Before looking at it: many at once count too.
        let too_many = if !limits.code.allow(&key).await? {
            Some(&self.said().too_many)
        } else if matches!(code, Code::App(_))
            && !limits.code_account.allow(&id.to_string()).await?
        {
            Some(&step.texts.too_many)
        } else {
            None
        };
        if let Some(text) = too_many {
            tracing::warn!("codes of {who} blocked from {address}: too many attempts");
            return Ok(Err((StatusCode::TOO_MANY_REQUESTS, text)));
        }
        let (right, wrong) = match code {
            Code::App(code) => (self.use_app_code(id, code).await?, &step.texts.wrong_code),
            Code::Recovery(code) => {
                let digest = recovery_digest(id, code);
                let used = store::use_recovery(db, id, &digest).await?;
                (used, &step.texts.wrong_recovery)
            }
        };
        if !right {
            tracing::warn!("wrong code from {address}: {who}");
            return Ok(Err((StatusCode::UNPROCESSABLE_ENTITY, wrong)));
        }
        if matches!(code, Code::Recovery(_)) {
            tracing::warn!("{who} used a recovery code");
        }
        limits.code.clear(&key).await;
        Ok(Ok(()))
    }

    async fn use_app_code(&self, account: i64, code: &str) -> Result<bool, WebError> {
        let Some(kept) = store::find(&self.0.db, account).await? else {
            return Ok(false);
        };
        let step = self.step()?;
        let cipher = step.cipher();
        let secret = cipher.open(account, &kept.secret)?;
        let Some(moment) = secret.step_of(code, kept.now, kept.last_step) else {
            return Ok(false);
        };
        // From before having a key.
        let plain = step.key.is_some() && kept.secret.starts_with("plain:");
        let stays = match plain {
            true => cipher.close(account, &secret)?,
            false => kept.secret.clone(),
        };
        store::use_step(&self.0.db, account, [&kept.secret, &stays], moment).await
    }

    /// Its part in the page of the account.
    pub(super) async fn step_card(&self, account: &Account) -> Result<Html, WebError> {
        let Some(step) = &self.0.second_step else {
            return Ok(html! {});
        };
        let texts = &step.texts;
        let on = store::find(&self.0.db, account.id).await?.is_some();
        let content = html! {
            p { (if on { &texts.is_on } else { &texts.about }) }
            @if on { p { (self.codes_left(account).await?) } }
            p { a.button.neutral href=(PAGE) { (if on { &texts.change } else { &texts.set_up }) } }
        };
        Ok(Card::new(content).title(&texts.title).to_html())
    }

    async fn codes_left(&self, account: &Account) -> Result<String, WebError> {
        let count = store::count_codes(&self.0.db, account.id).await?;
        let text = &self.step()?.texts.codes_left;
        Ok(text.replace("{count}", &count.to_string()))
    }

    fn code_fields(
        &self,
        f: &mut Fields,
        texts: &SecondStepTexts,
        next: &str,
        recovery: bool,
    ) -> Code {
        f.texts(self.said().form.clone());
        let next = f.hidden("next", next.to_owned());
        let recovery = f.hidden("recovery", recovery);
        let code = if recovery {
            f.add(self.any_code(&texts.recovery_code), "")
        } else {
            f.html(html! { p { (texts.enter_text) } });
            self.app_code(f, &texts.code)
        };
        // It goes on to the same place.
        let other = with_next("/login/code", &next);
        let other = match (recovery, other.contains('?')) {
            (true, _) => other,
            (false, true) => format!("{other}&recovery=true"),
            (false, false) => format!("{other}?recovery=true"),
        };
        let text = if recovery {
            &texts.use_app
        } else {
            &texts.use_recovery
        };
        f.html(html! { p { a href=(other) { (text) } } });
        Code::read(&code)
    }

    fn code_form(&self, fields: &Fields) -> Html {
        own_form("/login/code", &self.said().sign_in, fields)
    }

    fn app_code(&self, f: &mut Fields, label: &str) -> String {
        let label = label.to_owned();
        let code = f.custom("code", "", move |_, error| {
            CodeField::new("code", &label).error(error).to_html()
        });
        if code.is_empty() {
            f.error("code", &self.said().form.required);
        }
        code
    }

    /// A field for a code that can have letters.
    fn any_code(&self, label: &str) -> Field {
        Field::new("code", label)
            .autocomplete("one-time-code")
            .max_length(60)
            .required()
    }

    fn set_up_fields(
        &self,
        f: &mut Fields,
        texts: &SecondStepTexts,
        (account, required): (&Account, bool),
        [secret, next]: [&str; 2],
    ) -> [String; 3] {
        let said = self.said();
        f.texts(said.form.clone());
        if required {
            // Here, so that it goes away with the form.
            f.html(Alert::new(&texts.required, Tone::Warning).to_html());
        }
        let next = f.hidden("next", next.to_owned());
        // Only this person has it, until they show that their app does too.
        let secret = f.hidden("secret", secret.to_owned());
        if let Some(secret) = Secret::read(&secret) {
            let url = secret.url(self.0.site.name(), &account.email);
            f.html(html! {
                @if let Some(picture) = totp::qr(&url, &texts.picture) {
                    p { (texts.scan) }
                    p { (picture) }
                }
                p { a href=(url) { (texts.same_device) } }
                p { (texts.type_key) }
                (CopyText::new(in_groups(&secret.text(), " ")))
            });
        }
        let code = self.app_code(f, &texts.code);
        whose(f, &account.email);
        let current = self.password("current", &said.current_password, "current-password");
        [code, f.add(current, ""), next]
    }

    /// The form of whoever has it already.
    fn change_step_fields(
        &self,
        f: &mut Fields,
        texts: &SecondStepTexts,
        account: &Account,
        left: &str,
    ) -> (Change, Code, String) {
        let said = self.said();
        f.texts(said.form.clone());
        f.html(html! { p { (texts.is_on) } p { (left) } });
        let options = [
            (Change::Codes, "codes", &texts.new_codes),
            (Change::Off, "off", &texts.turn_off),
        ];
        let what = f.choose(RadioGroup::new("what", &texts.what), Change::Codes, options);
        let code = f.add(self.any_code(&texts.any_code), "");
        whose(f, &account.email);
        let current = self.password("current", &said.current_password, "current-password");
        (what, Code::read(&code), f.add(current, ""))
    }

    /// Checks the password in the forms of the second step. What it says is as in `use_code`.
    async fn check_password(
        &self,
        account: &Account,
        password: String,
    ) -> Result<Result<(), (StatusCode, &str)>, WebError> {
        let said = self.said();
        // The same limit as to change it: whoever finds a session open can't keep guessing.
        if !self.0.limits.change.allow(&account.id.to_string()).await? {
            return Ok(Err((StatusCode::TOO_MANY_REQUESTS, &said.too_many)));
        }
        if !is_password(self, account, password).await? {
            return Ok(Err((StatusCode::UNPROCESSABLE_ENTITY, &said.wrong_current)));
        }
        Ok(Ok(()))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Change {
    Codes,
    Off,
}

fn set_up_form(texts: &SecondStepTexts, fields: &Fields) -> Html {
    own_form(PAGE, &texts.turn_on, fields)
}

fn change_form(texts: &SecondStepTexts, fields: &Fields) -> Html {
    own_form("/account/second-step/change", &texts.confirm, fields)
}

/// The recovery codes, instead of the form.
fn codes_view(texts: &SecondStepTexts, said: &str, codes: &str, next: &str) -> Html {
    let next = if is_local(next) { next } else { "/account" };
    html! {
        (Alert::new(said, Tone::Success))
        p { (texts.codes_text) }
        (CodeBlock::new(codes).title(&texts.codes))
        p { a.button.primary href=(next) { (texts.go_on) } }
    }
}

async fn code_page(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
    Query(asked): Query<Sent>,
) -> Result<Response, WebError> {
    let (texts, next) = (&accounts.step()?.texts, value(&asked, "next"));
    if accounts.waiting(&headers).await?.is_none() {
        return Ok(redirect(&headers, &with_next("/login", &next)));
    }
    let recovery = value(&asked, "recovery") == "true";
    let fields = Fields::new(|f| accounts.code_fields(f, texts, &next, recovery));
    let form = Card::new(accounts.code_form(&fields));
    let page = accounts.public_page(&texts.enter_code, form);
    Ok(page.into_response())
}

async fn enter_code(
    State(accounts): State<Accounts>,
    client: ClientIp,
    headers: HeaderMap,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let (texts, next) = (&accounts.step()?.texts, value(&sent, "next"));
    let expired = || {
        let content = html! {
            (Alert::new(&texts.expired, Tone::Warning))
            p { a href=(with_next("/login", &next)) { (accounts.said().sign_in) } }
        };
        (StatusCode::UNPROCESSABLE_ENTITY, content).into_response()
    };
    let Some((account, digest)) = accounts.waiting(&headers).await? else {
        return Ok(expired());
    };
    let read = Fields::read(sent, |f| accounts.code_fields(f, texts, "", false));
    let (code, mut fields) = match read {
        Ok(read) => read,
        Err(fields) => return Ok((fields.status(), accounts.code_form(&fields)).into_response()),
    };
    if let Err((status, text)) = accounts.use_code(&account, &client.key(), &code).await? {
        fields.error("code", text);
        return Ok((status, accounts.code_form(&fields)).into_response());
    }
    if !store::end(&accounts.0.db, &digest).await? {
        return Ok(expired());
    }
    let entered = accounts.enter(&headers, &account, &next, Verified(true));
    let Some(mut response) = entered.await? else {
        return Ok(expired());
    };
    if matches!(code, Code::Recovery(_)) {
        accounts.tell(account.id, News::Recovery).await;
    }
    let clear = set_cookie(COOKIE, "", 0);
    response.headers_mut().append(header::SET_COOKIE, clear);
    Ok(response)
}

async fn step_page(
    State(accounts): State<Accounts>,
    account: Account,
    Extension(verified): Extension<Verified>,
    Query(asked): Query<Sent>,
) -> Result<Html, WebError> {
    let (db, texts) = (&accounts.0.db, &accounts.step()?.texts);
    let required = accounts.requires_step(&account, verified);
    let form = if store::find(db, account.id).await?.is_some() {
        let left = accounts.codes_left(&account).await?;
        let fields = Fields::new(|f| accounts.change_step_fields(f, texts, &account, &left));
        change_form(texts, &fields)
    } else if has_password(&accounts, &account).await? {
        let secrets = [&*Secret::new()?.text(), &*value(&asked, "next")];
        let fields =
            Fields::new(|f| accounts.set_up_fields(f, texts, (&account, required), secrets));
        set_up_form(texts, &fields)
    } else {
        html! { p { (texts.no_password) } }
    };
    let card = Card::new(form);
    if required {
        // Without the menu: nothing else can be opened yet.
        let content = html! {
            (card)
            (Button::new(&accounts.said().sign_out).hx(Hx::post("/logout")))
        };
        return Ok(accounts.public_page(&texts.title, content));
    }
    let content = html! { div.narrow { (card) } };
    Ok(accounts
        .site(&account)
        .page(&texts.title, "/account", content))
}

async fn turn_on(
    State(accounts): State<Accounts>,
    account: Account,
    Extension(verified): Extension<Verified>,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let (db, step) = (&accounts.0.db, accounts.step()?);
    let texts = &step.texts;
    let required = accounts.requires_step(&account, verified);
    let secret = Secret::read(&value(&sent, "secret")).ok_or(WebError::NotFound)?;
    let read = Fields::read(sent, |f| {
        accounts.set_up_fields(f, texts, (&account, required), ["", ""])
    });
    let ([code, password, next], mut fields) = match read {
        Ok(read) => read,
        Err(fields) => return Ok((fields.status(), set_up_form(texts, &fields)).into_response()),
    };
    if let Err((status, text)) = accounts.check_password(&account, password).await? {
        fields.error("current", text);
        return Ok((status, set_up_form(texts, &fields)).into_response());
    }
    let mut failed = |field: &str, text: &str| {
        fields.error(field, text);
        Ok((fields.status(), set_up_form(texts, &fields)).into_response())
    };
    // Its own page has the secret: there is nothing to guess.
    let code = code.replace(' ', "");
    let Some(moment) = secret.step_of(&code, store::now(db).await?, 0) else {
        return failed("code", &texts.wrong_code);
    };
    let kept = step.cipher().close(account.id, &secret)?;
    let (codes, digests) = recovery_codes(account.id)?;
    let on = store::turn_on(db, &account, &kept, moment, &digests).await?;
    let Some(account) = on else {
        return failed("current", &accounts.said().changed_meanwhile);
    };
    accounts
        .0
        .limits
        .change
        .clear(&account.id.to_string())
        .await;
    tracing::info!("{} turned on the second step", account.actor().0);
    accounts.tell(account.id, News::StepOn).await;
    let cookie = again(&accounts, &account, Verified(true)).await?;
    let view = codes_view(texts, &texts.turned_on, &codes, &next);
    Ok((cookie, view).into_response())
}

async fn change(
    State(accounts): State<Accounts>,
    account: Account,
    client: ClientIp,
    headers: HeaderMap,
    Form(sent): Form<Sent>,
) -> Result<Response, WebError> {
    let (db, texts) = (&accounts.0.db, &accounts.step()?.texts);
    let left = accounts.codes_left(&account).await?;
    let read = Fields::read(sent, |f| {
        accounts.change_step_fields(f, texts, &account, &left)
    });
    let ((what, code, password), mut fields) = match read {
        Ok(read) => read,
        Err(fields) => return Ok((fields.status(), change_form(texts, &fields)).into_response()),
    };
    let mut failed = |field: &str, status: StatusCode, text: &str| {
        fields.error(field, text);
        Ok((status, change_form(texts, &fields)).into_response())
    };
    if let Err((status, text)) = accounts.check_password(&account, password).await? {
        return failed("current", status, text);
    }
    if let Err((status, text)) = accounts.use_code(&account, &client.key(), &code).await? {
        return failed("code", status, text);
    }
    accounts
        .0
        .limits
        .change
        .clear(&account.id.to_string())
        .await;
    let (who, meanwhile) = (account.actor().0, &accounts.said().changed_meanwhile);
    match what {
        Change::Codes => {
            let (codes, digests) = recovery_codes(account.id)?;
            if !store::new_codes(db, &account, &digests).await? {
                return failed("current", StatusCode::UNPROCESSABLE_ENTITY, meanwhile);
            }
            tracing::info!("{who} replaced their recovery codes");
            Ok(codes_view(texts, &texts.codes_replaced, &codes, "/account").into_response())
        }
        Change::Off => {
            let Some(account) = store::turn_off(db, &account).await? else {
                return failed("current", StatusCode::UNPROCESSABLE_ENTITY, meanwhile);
            };
            tracing::warn!("{who} turned off the second step");
            accounts.tell(account.id, News::StepOff).await;
            // This session no longer has it. If the role needs it, they set it up again.
            let cookie = again(&accounts, &account, Verified(false)).await?;
            if accounts.requires_step(&account, Verified(false)) {
                return Ok((cookie, redirect(&headers, PAGE)).into_response());
            }
            let view = html! {
                (Alert::new(&texts.turned_off, Tone::Success))
                p { a href="/account" { (accounts.said().your_account) } }
            };
            Ok((cookie, view).into_response())
        }
    }
}

/// Without one, another service signs them in.
async fn has_password(accounts: &Accounts, account: &Account) -> Result<bool, WebError> {
    let found = super::store::find(&accounts.0.db, &account.email).await?;
    Ok(found.is_some_and(|(_, hash)| !hash.is_empty()))
}
