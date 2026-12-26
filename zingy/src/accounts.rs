//! Who can sign in to your application, kept in its database. See [`Accounts`].

#[cfg(all(feature = "mail", feature = "jobs"))]
mod emails;
mod limits;
mod pages;
mod second_step;
mod store;
#[cfg(test)]
mod tests;

pub use pages::AccountTexts;
pub use second_step::{SecondStep, SecondStepTexts};

use crate::{
    Actor, Database, Site, WebError,
    auth::{SessionToken, digest, hash_password, random_token, redirect},
    components::Button,
    fields::valid_email,
    hx::Hx,
};
use axum::{
    Router,
    extract::{FromRequestParts, OriginalUri, Request, State},
    http::{HeaderMap, HeaderValue, Method, header, request::Parts},
    middleware::{self, Next},
    response::{IntoResponse, Response},
};
use limits::Limit;
use maud::html;
use std::{collections::HashSet, pin::Pin, sync::Arc, time::Duration};

/// How long the links to choose a password work.
const LINK: Duration = Duration::from_secs(24 * 60 * 60);

/// Accounts and sessions: signing in and out, the first account, the links to choose a password,
/// and the page where each person changes theirs.
///
/// ```no_run
/// use axum::{Router, routing::get};
/// use zingy::{Account, Accounts, Database, prelude::*};
///
/// async fn run(db: Database) -> Result<(), Box<dyn std::error::Error>> {
///     // The address is the one that people write, for the links.
///     let accounts = Accounts::new(db, Site::new("Tasks").link("Tasks", "/"), "https://tasks.example.com");
///     accounts.prepare().await?;
///     if let Some(link) = accounts.setup_link().await? {
///         println!("Create the first account at {link}");
///     }
///     let settings = accounts.only(["admin"], Router::new().route("/settings", get(settings)));
///     let tasks = Router::new().route("/", get(tasks)).with_state(accounts.clone());
///     let routes = accounts.protect(tasks.merge(settings)).merge(accounts.routes());
///     Ok(zingy::serve(routes, "127.0.0.1:3000").await?)
/// }
///
/// async fn tasks(
///     axum::extract::State(accounts): axum::extract::State<Accounts>,
///     // Whoever is asking.
///     me: Account,
/// ) -> Html {
///     // With their name and the button to sign out.
///     accounts.site(&me).page("Tasks", "/", html! { p { "Hello, " (me.name) } })
/// }
/// # async fn settings() {}
/// ```
///
/// # Its pages
///
/// [`Self::routes`] has `/login`, `/logout`, `/setup`, `/password` and `/account`. They use your
/// [`Site`], and [`Self::texts`] changes what they say. Sending emails adds `/forgot`, and a
/// second step, `/login/code` and `/account/second-step`.
///
/// # Its emails
///
/// Without them, you give each person their [`Self::password_link`]. With the features `mail` and
/// `jobs`, `emails` sends the links: the page to sign in has another one, `/forgot`, for whoever
/// has forgotten their password, and `send_password_link` invites someone, or helps them.
///
#[cfg_attr(all(feature = "mail", feature = "jobs"), doc = "```no_run")]
#[cfg_attr(not(all(feature = "mail", feature = "jobs")), doc = "```ignore")]
/// # use zingy::{Accounts, Database, Jobs, Mailer, Site, WebError};
/// # async fn run(db: Database, site: Site, mailer: Mailer) -> Result<(), WebError> {
/// let jobs = Jobs::new(db.clone());
/// let accounts = Accounts::new(db, site, "https://tasks.example.com").emails(&jobs, mailer);
/// accounts.prepare().await?;
/// jobs.prepare().await?;
/// let running = jobs.start();
/// if let Some(eva) = accounts.create("Eva", "eva@example.com", "editor").await? {
///     accounts.send_password_link(eva.id).await?;
/// }
/// // … serve the application, and then:
/// running.stop().await;
/// # Ok(())
/// # }
/// ```
///
/// The links begin with the address given to [`Self::new`], and never with what the request says,
/// which anyone can write. So if that address is wrong, the links don't work.
///
/// `/forgot` answers the same whether the email has an account or not. Every 15 minutes, up to 3
/// emails are sent to each one that is typed, and up to 30 are asked for from each address.
///
/// # A second step
///
/// With [`Self::second_step`], signing in can also ask for the code of an authenticator app.
/// [`SecondStep`] explains it.
///
/// # Its tables
///
/// They are `zingy_accounts`, `zingy_sessions` and `zingy_account_links`, and for the second step
/// `zingy_second_steps`, `zingy_recovery_codes` and `zingy_sign_ins`. Yours can refer to
/// `zingy_accounts (id)`, a `BIGINT`: call [`Self::prepare`] before your own migrations. Don't
/// write in them. For what else you know about each person, make a table of yours with that id.
///
/// Accounts are deactivated, not deleted, so that what they did still has an author.
///
/// # What it takes care of
///
/// Passwords are kept with Argon2id, and of sessions and links only a digest is kept. Changing a
/// password closes the other sessions, and so does deactivating an account. Attempts to sign in
/// are limited, in the memory of each copy of the application unless you call
/// [`Self::share_limits`]. `mount`, which [`serve`](crate::serve)
/// already includes, rejects the requests that come from other sites.
///
/// The limits use the address of [`ClientIp`](crate::client::ClientIp), which only believes a proxy
/// on the same computer. Behind one on another, or in another container, everybody has the address
/// of the proxy, and 100 attempts in 15 minutes stop anyone else from signing in for a while. The
/// same happens in `/forgot` with 30.
///
/// The session cookie needs HTTPS, except in `localhost`. In Safari, also there: while you develop,
/// use another browser, or put a proxy with a certificate in front.
#[derive(Clone)]
pub struct Accounts(Arc<Settings>);

type Adapt = Arc<dyn Fn(Site, &Account) -> Site + Send + Sync>;

#[derive(Clone)]
struct Settings {
    db: Database,
    site: Site,
    adapt: Adapt,
    address: String,
    texts: AccountTexts,
    session: Duration,
    manager: String,
    limits: Limits,
    emails: Option<Arc<dyn Emails>>,
    second_step: Option<SecondStep>,
}

/// What sends the emails. Only the features `mail` and `jobs` have one: like this, the rest
/// doesn't need to know about them.
trait Emails: Send + Sync {
    /// Adds the job that sends a link to an account, given its id or an email that may have none.
    fn add(
        &self,
        to: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = Result<(), WebError>> + Send + '_>>;

    /// Adds the job that tells someone what has happened to their account.
    fn tell(
        &self,
        account: i64,
        news: News,
    ) -> Pin<Box<dyn Future<Output = Result<(), WebError>> + Send + '_>>;

    fn set_texts(&self, texts: &AccountTexts, step: Option<&SecondStepTexts>);
}

/// What has happened to an account, that its owner has to know in case it wasn't them.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "jobs", derive(serde::Serialize, serde::Deserialize))]
enum News {
    /// They already had another one.
    Password,
    StepOn,
    StepOff,
    StepRemoved,
    /// They have signed in with a recovery code.
    Recovery,
}

/// How many times each thing can be tried every 15 minutes, unless it says otherwise.
#[derive(Clone)]
struct Limits {
    /// Per account and address: whoever is guessing from one doesn't lock out the owner.
    pair: Limit,
    /// Per account, for attacks from many addresses. Those do lock out the owner for a while.
    account: Limit,
    /// Per address, for attacks on many accounts. High, because a whole office can share one.
    address: Limit,
    change: Limit,
    /// Links asked for, per address. Apart from the others: asking for them doesn't stop anyone
    /// from signing in.
    forgot: Limit,
    /// Links asked for, per email: few reach someone who has not asked for them.
    forgot_email: Limit,
    /// Codes of the second step, per account and address.
    code: Limit,
    /// Codes of the app, per account, every hour. They are short, so somebody who knows the
    /// password could guess one from many addresses. The recovery codes are left out: they
    /// can't be guessed, and the owner always has that way in.
    code_account: Limit,
}

impl Limits {
    /// With a database, the ones of all the copies count together.
    fn new(shared: Option<&Database>) -> Self {
        let limit = |name, max| Limit::new(shared, name, max);
        Self {
            pair: limit("pair", 10),
            account: limit("account", 50),
            address: limit("address", 100),
            change: limit("change", 10),
            forgot: limit("forgot", 30),
            forgot_email: limit("forgot_email", 3),
            code: limit("code", 10),
            code_account: Limit::every(shared, "code_account", 30, Duration::from_secs(60 * 60)),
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

/// Whether a session passed the second step, or the application opened it by itself. Not if it
/// only has the password.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Verified(bool);

struct Session {
    account: Account,
    verified: Verified,
    /// Whether the account has a second step.
    has_step: bool,
}

/// Someone who can sign in.
///
/// As an argument of a handler, it is whoever makes the request. Its route has to be inside
/// [`Accounts::protect`] or [`Accounts::only`]; otherwise, it answers with an error.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub email: String,
    /// One of yours, such as `editor`. Zingy only knows the one of [`Accounts::manager_role`].
    pub role: String,
    /// Whether they can sign in.
    pub active: bool,
    /// Goes up each time that [`Accounts::update`] saves it. Send it with the form that edits it,
    /// to notice if someone else changes it meanwhile.
    pub version: i64,
    /// The one that its sessions need.
    epoch: i64,
}

impl Account {
    /// How it appears in the logs: without its name or its email, because they are kept and copied.
    pub fn actor(&self) -> Actor {
        Actor(format!("account:{}", self.id))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Account {
    type Rejection = WebError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, WebError> {
        parts.extensions.get().cloned().ok_or_else(|| {
            let path = parts.uri.path();
            WebError::Internal(format!("{path} isn't inside `Accounts::protect`"))
        })
    }
}

/// What happened when saving an account. Only with the first one something is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Yes,
    /// Someone else has changed it since that version.
    Outdated,
    EmailTaken,
    /// Nobody else active has the role of [`Accounts::manager_role`]. Whoever hasn't chosen a
    /// password yet doesn't count, unless this account has none either.
    LastManager,
}

impl Accounts {
    /// `site` is the one of your application, and `address` is where people open it, such as
    /// `https://tasks.example.com`.
    pub fn new(db: Database, site: Site, address: impl Into<String>) -> Self {
        Self(Arc::new(Settings {
            db,
            site,
            adapt: Arc::new(|site, _| site),
            address: address.into().trim_end_matches('/').to_owned(),
            texts: AccountTexts::default(),
            session: Duration::from_secs(12 * 60 * 60),
            manager: "admin".into(),
            limits: Limits::new(None),
            emails: None,
            second_step: None,
        }))
    }

    fn set(mut self, change: impl FnOnce(&mut Settings)) -> Self {
        let settings = Arc::make_mut(&mut self.0);
        change(settings);
        if let Some(emails) = &settings.emails {
            let step = settings.second_step.as_ref().map(SecondStep::own_texts);
            emails.set_texts(&settings.texts, step);
        }
        self
    }

    /// Changes the site for each person who has signed in, such as with the links of their role.
    /// It is also the one of the page of their account.
    ///
    /// ```no_run
    /// # use zingy::{Accounts, Database, Site};
    /// # fn accounts(db: Database) -> Accounts {
    /// let site = Site::new("Tasks").link("Tasks", "/");
    /// Accounts::new(db, site, "https://tasks.example.com").adapt(|site, me| match me.role.as_str() {
    ///     "admin" => site.link("Settings", "/settings"),
    ///     _ => site,
    /// })
    /// # }
    /// ```
    pub fn adapt(self, change: impl Fn(Site, &Account) -> Site + Send + Sync + 'static) -> Self {
        self.set(|settings| settings.adapt = Arc::new(change))
    }

    /// What its pages and its emails say, in words of your own. To change only the language,
    /// there is [`set_language`](crate::set_language).
    pub fn texts(self, texts: AccountTexts) -> Self {
        self.set(|settings| settings.texts = texts)
    }

    /// How long a session lasts, even if it is being used. Defaults to 12 hours.
    pub fn session(self, duration: Duration) -> Self {
        self.set(|settings| settings.session = duration)
    }

    /// The role of the first account, and the one that somebody active must always have.
    /// Defaults to `admin`.
    pub fn manager_role(self, role: impl Into<String>) -> Self {
        self.set(|settings| settings.manager = role.into())
    }

    /// Counts the attempts of all the copies of the application together, in the database. Without
    /// it, each copy has its own count, so with two of them there can be twice as many.
    ///
    /// Each time that someone signs in, it asks the database a few times more. With only one copy
    /// it is of little use: a restart doesn't forget the attempts. See
    /// [`SharedAttempts`](crate::auth::SharedAttempts) for what it keeps, in the table
    /// `zingy_attempts`, that [`Self::prepare`] creates.
    pub fn share_limits(self) -> Self {
        self.set(|settings| settings.limits = Limits::new(Some(&settings.db)))
    }

    /// Sends the links to choose a password by email, and adds the page for whoever has forgotten
    /// theirs. Call it before [`Self::routes`] and [`Jobs::start`](crate::Jobs::start). The other
    /// settings can come before or after.
    ///
    /// With a [`SecondStep`], it also tells each person when theirs is turned on, turned off or
    /// removed, in case it wasn't them.
    ///
    /// The emails are jobs called `zingy password` and `zingy second step`: don't use those names
    /// for yours. They only keep the id of the account, or the email that was typed. The link is
    /// created when it is sent.
    ///
    /// # Panics
    ///
    /// If those jobs already have a function, such as when it is called twice.
    #[cfg(all(feature = "mail", feature = "jobs"))]
    pub fn emails(self, jobs: &crate::Jobs, mailer: crate::Mailer) -> Self {
        let sender = emails::Sender::new(&self, jobs, mailer);
        self.set(|settings| settings.emails = Some(Arc::new(sender)))
    }

    /// Lets each person add a second step to sign in, or requires it for some roles:
    ///
    /// ```no_run
    /// # use zingy::{Accounts, accounts::SecondStep};
    /// # fn with(accounts: Accounts) -> Accounts {
    /// accounts.second_step(SecondStep::required(["admin"]))
    /// # }
    /// ```
    ///
    /// Call it before [`Self::routes`], [`Self::protect`] and [`Self::only`], which are the ones
    /// that ask for it. Without it, nobody is asked for a code, not even whoever set one up.
    pub fn second_step(self, step: SecondStep) -> Self {
        self.set(|settings| settings.second_step = Some(step))
    }

    /// Whether it sends the links by email, because `emails` was called.
    pub fn sends_emails(&self) -> bool {
        self.0.emails.is_some()
    }

    /// Sends a [`Self::password_link`] to the email of the account, in the background: an
    /// invitation if it has no password yet, or else a link to change it. It is
    /// [`WebError::NotFound`] if the account isn't there, or isn't active, and
    /// [`WebError::Internal`] without [`Self::emails`].
    #[cfg(all(feature = "mail", feature = "jobs"))]
    pub async fn send_password_link(&self, id: i64) -> Result<(), WebError> {
        let Some(emails) = &self.0.emails else {
            let error = "call `Accounts::emails` to send links";
            return Err(WebError::Internal(error.into()));
        };
        if !self.get(id).await?.active {
            return Err(WebError::NotFound);
        }
        emails.add(id.into()).await
    }

    /// Creates its tables, or updates them. Call it when the application starts.
    pub async fn prepare(&self) -> Result<(), WebError> {
        check("role", &self.0.manager, 50)?;
        if let Some(step) = &self.0.second_step {
            step.check()?;
        }
        store::prepare(&self.0.db).await?;
        // They all have the same table.
        self.0.limits.pair.prepare().await
    }

    /// While there are no accounts, a link to create the first one, for 24 hours. Show it only
    /// where you can see it, such as the console: whoever has it becomes the manager. Each time,
    /// also when another copy of the application starts, the previous link stops working.
    pub async fn setup_link(&self) -> Result<Option<String>, WebError> {
        if store::any(&self.0.db).await? {
            return Ok(None);
        }
        let token = random_token()?;
        store::create_setup(&self.0.db, &hex(&token), LINK).await?;
        Ok(Some(format!("{}/setup?token={token}", self.0.address)))
    }

    /// The pages to sign in and out, and the one of each account. Merge them outside
    /// [`Self::protect`]: the ones that need it are already protected.
    pub fn routes<S: Clone + Send + Sync + 'static>(&self) -> Router<S> {
        pages::routes(self)
    }

    /// Lets a request through only if whoever makes it has signed in. The others go to the page
    /// to sign in, and come back afterwards.
    ///
    /// It protects the routes that are already there: not their `fallback`, nor what is added to
    /// the result.
    ///
    /// # Panics
    ///
    /// If there are no routes.
    pub fn protect<S: Clone + Send + Sync + 'static>(&self, routes: Router<S>) -> Router<S> {
        routes.route_layer(middleware::from_fn_with_state(self.clone(), require))
    }

    /// Like [`Self::protect`], but only for these roles. The others receive
    /// [`WebError::Forbidden`]. It can also go inside the routes of [`Self::protect`],
    /// and like it, it leaves out their `fallback`.
    ///
    /// # Panics
    ///
    /// If there are no routes.
    pub fn only<S: Clone + Send + Sync + 'static>(
        &self,
        roles: impl IntoIterator<Item = impl Into<String>>,
        routes: Router<S>,
    ) -> Router<S> {
        let roles: Arc<[String]> = roles.into_iter().map(Into::into).collect();
        let check = move |account: Account, request: Request, next: Next| {
            let allowed = roles.contains(&account.role);
            async move {
                if allowed {
                    Ok(next.run(request).await)
                } else {
                    Err(WebError::Forbidden)
                }
            }
        };
        self.protect(routes.route_layer(middleware::from_fn(check)))
    }

    /// Your site, for the pages of someone who has signed in: with the link to their account, the
    /// button to sign out and what [`Self::adapt`] changes.
    pub fn site(&self, account: &Account) -> Site {
        let content = html! {
            a href="/account" { (account.name) }
            (Button::new(&self.0.texts.sign_out).hx(Hx::post("/logout")))
        };
        (self.0.adapt)(self.0.site.clone().account(content), account)
    }

    /// Everyone, by name.
    pub async fn list(&self) -> Result<Vec<Account>, WebError> {
        store::list(&self.0.db).await
    }

    /// If there is none with this id, it is [`WebError::NotFound`].
    pub async fn get(&self, id: i64) -> Result<Account, WebError> {
        let account = store::get(&self.0.db, id).await?;
        account.ok_or(WebError::NotFound)
    }

    /// Creates an account without a password: give them a [`Self::password_link`], or send it
    /// with `send_password_link`. It is `None` if the email is taken, even if it is written with
    /// other capitals.
    ///
    /// Check first what someone has typed, as with [`Fields`](crate::Fields): the name has up to
    /// 80 characters and the role up to 50, and the email has to pass
    /// [`valid_email`]. Otherwise, it is [`WebError::Internal`].
    pub async fn create(
        &self,
        name: &str,
        email: &str,
        role: &str,
    ) -> Result<Option<Account>, WebError> {
        check_all(name, email, role)?;
        store::create(&self.0.db, name, email, role).await
    }

    /// Saves the name, the email, the role and whether it is active. Deactivating it closes its
    /// sessions, and its [`Self::password_link`] stops working, as when its email changes. The
    /// rules are the ones of [`Self::create`].
    ///
    /// ```no_run
    /// # use zingy::{Accounts, WebError, accounts::Saved};
    /// # async fn promote(accounts: Accounts) -> Result<(), WebError> {
    /// let mut account = accounts.get(7).await?;
    /// account.role = "editor".into();
    /// if accounts.update(&account).await? == Saved::LastManager {
    ///     // Say that there must be someone else.
    /// }
    /// # Ok(())
    /// # }
    /// ```
    pub async fn update(&self, account: &Account) -> Result<Saved, WebError> {
        check_all(&account.name, &account.email, &account.role)?;
        store::update(&self.0.db, account, &self.0.manager).await
    }

    /// A link for someone to choose their password, the first one or a new one. It works once,
    /// for 24 hours, and the previous one stops working. Whoever has it can sign in as them,
    /// unless they have a [`SecondStep`], so send it only to their email, as `send_password_link`
    /// does, or give it to them in person.
    ///
    /// If the account isn't there, or isn't active, it is [`WebError::NotFound`].
    pub async fn password_link(&self, id: i64) -> Result<String, WebError> {
        let token = self.new_link(id).await?.ok_or(WebError::NotFound)?;
        Ok(self.link(&token))
    }

    /// The secret of a new link, or `None` if the account isn't there or isn't active.
    async fn new_link(&self, id: i64) -> Result<Option<String>, WebError> {
        let token = random_token()?;
        let created = store::create_password_link(&self.0.db, id, &hex(&token), LINK).await?;
        Ok(created.then_some(token))
    }

    fn link(&self, token: &str) -> String {
        format!("{}/password?token={token}", self.0.address)
    }

    /// The ids of the accounts that have a [`SecondStep`], such as to show it in a list.
    pub async fn second_steps(&self) -> Result<HashSet<i64>, WebError> {
        second_step::store::all(&self.0.db).await
    }

    /// Tells someone by email, if it sends them. It has already happened: if it can't be saved,
    /// the log says so and it goes on.
    async fn tell(&self, account: i64, news: News) {
        let Some(emails) = &self.0.emails else {
            return;
        };
        if let Err(error) = emails.tell(account, news).await {
            tracing::error!("account:{account} won't be told about {news:?}: {error}");
        }
    }

    /// Takes the [`SecondStep`] away from someone who has lost their app and their recovery
    /// codes, closes their sessions and writes it in the log. Then their password is enough to
    /// sign in, so make sure first that it is them who ask for it. `false` if they had none. With
    /// `emails`, they are told.
    ///
    /// If the account isn't there, it is [`WebError::NotFound`].
    pub async fn remove_second_step(&self, id: i64) -> Result<bool, WebError> {
        let removed = second_step::store::remove(&self.0.db, id).await?;
        if removed {
            tracing::warn!("the application removed the second step of account:{id}");
            self.tell(id, News::StepRemoved).await;
        }
        Ok(removed)
    }

    /// Opens a session without a password, and returns the `Set-Cookie` header for their
    /// browser. For when you already know who they are: in your tests, or because another
    /// service has said so. If the account isn't active, it is [`WebError::Forbidden`].
    ///
    /// These sessions don't ask for a [`SecondStep`], nor to set one up: whoever has said who
    /// they are takes care of it.
    pub async fn start_session(&self, account: &Account) -> Result<HeaderValue, WebError> {
        self.open_session(account, Verified(true)).await
    }

    async fn open_session(
        &self,
        account: &Account,
        verified: Verified,
    ) -> Result<HeaderValue, WebError> {
        let token = SessionToken::new()?;
        let (digest, duration) = (as_text(&token.digest()), self.0.session);
        if !store::create_session(&self.0.db, &digest, account, verified, duration).await? {
            return Err(WebError::Forbidden);
        }
        Ok(token.cookie(duration))
    }

    /// Whose session a request has, if any. For the pages that anyone can open. Whoever still has
    /// to set up a [`SecondStep`] is nobody here.
    pub async fn who(&self, headers: &HeaderMap) -> Result<Option<Account>, WebError> {
        let session = self.find_session(headers).await?;
        let session = session.filter(|session| !self.must_set_up(session));
        Ok(session.map(|session| session.account))
    }

    /// The session of a request. One that only has the password isn't valid if the account has
    /// a second step.
    async fn find_session(&self, headers: &HeaderMap) -> Result<Option<Session>, WebError> {
        let Some(token) = SessionToken::from_headers(headers) else {
            return Ok(None);
        };
        let session = store::session(&self.0.db, &as_text(&token.digest())).await?;
        let asks = self.0.second_step.is_some();
        Ok(session.filter(|session| !asks || session.verified.0 || !session.has_step))
    }

    /// Creates the first account and returns it, unless the link is no longer valid.
    async fn create_first(
        &self,
        token: &str,
        [name, email]: [&str; 2],
        password: String,
    ) -> Result<Option<Account>, WebError> {
        check_all(name, email, &self.0.manager)?;
        let password = hash_password(password).await?;
        let values = [name, email, &self.0.manager, &password];
        if !store::create_first(&self.0.db, &hex(token), values).await? {
            return Ok(None);
        }
        let account = store::find(&self.0.db, email).await?;
        Ok(account.map(|(account, _)| account))
    }
}

/// What is kept of a random token.
fn hex(token: &str) -> String {
    as_text(&digest(token))
}

fn as_text(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn check(what: &str, value: &str, max: usize) -> Result<(), WebError> {
    let right = (1..=max).contains(&value.chars().count())
        && value.trim() == value
        && !value.contains(char::is_control);
    if right {
        return Ok(());
    }
    // Without the value, which can be private.
    Err(WebError::Internal(format!(
        "the {what} of an account needs from 1 to {max} characters, without spaces around them"
    )))
}

fn check_all(name: &str, email: &str, role: &str) -> Result<(), WebError> {
    check("name", name, 80)?;
    check("email", email, 254)?;
    check("role", role, 50)?;
    if !valid_email(email) {
        return Err(WebError::Internal(
            "the email of an account isn't valid".into(),
        ));
    }
    Ok(())
}

/// Lets a request through only with a valid session, and adds its [`Account`].
async fn require(
    State(accounts): State<Accounts>,
    request: Request,
    next: Next,
) -> Result<Response, WebError> {
    // One inside another has already looked for it.
    if request.extensions().get::<Account>().is_some() {
        return Ok(next.run(request).await);
    }
    let Some(session) = accounts.find_session(request.headers()).await? else {
        let url = login_url(&request);
        return Ok(no_store(redirect(request.headers(), &url)));
    };
    if accounts.must_set_up(&session) {
        let url = with_next(second_step::PAGE, &asked_page(&request));
        return Ok(no_store(redirect(request.headers(), &url)));
    }
    Ok(go_on(session, request, next).await)
}

/// Goes on with the request of someone who has signed in.
async fn go_on(session: Session, mut request: Request, next: Next) -> Response {
    let actor = session.account.actor();
    request.extensions_mut().insert(session.account);
    request.extensions_mut().insert(session.verified);
    let mut response = next.run(request).await;
    // Signing out has another one, or none.
    if response.extensions().get::<Actor>().is_none() {
        response.extensions_mut().insert(actor);
    }
    no_store(response)
}

/// Nothing private stays in the browser after signing out.
fn no_store(response: impl IntoResponse) -> Response {
    let mut response = response.into_response();
    let value = HeaderValue::from_static("no-store");
    response.headers_mut().insert(header::CACHE_CONTROL, value);
    response
}

/// The page to sign in, which then opens the one requested, such as the link in an email.
fn login_url(request: &Request) -> String {
    with_next("/login", &asked_page(request))
}

/// An address that later goes on to `next`, if it is one of this application.
fn with_next(url: &str, next: &str) -> String {
    if next == "/" || !is_local(next) {
        return url.into();
    }
    format!("{url}?next={}", encode(next))
}

/// The page that someone wanted to open. Empty if there is none.
fn asked_page(request: &Request) -> String {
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
        // Whole, also inside `Router::nest`, and without the server's name.
        let uri = request.extensions().get::<OriginalUri>();
        let uri = uri.map_or(request.uri(), |OriginalUri(uri)| uri);
        let page = uri.path_and_query().filter(|_| is_page);
        page.map(|page| page.as_str().to_owned())
    };
    url.unwrap_or_default()
}

/// Whether an address belongs to this application. Browsers read `\` as `/` and ignore tabs and
/// line breaks, so `//other.site` can be disguised.
fn is_local(url: &str) -> bool {
    url.len() <= 1000
        && url.starts_with('/')
        && !url.starts_with("//")
        // The rest can't go in a header, and browsers never send it.
        && url.bytes().all(|b| b != b'\\' && (b' '..=b'~').contains(&b))
}

/// A text as the value of an address.
fn encode(text: &str) -> String {
    let mut encoded = String::new();
    for byte in text.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' => {
                encoded.push(char::from(byte));
            }
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}
