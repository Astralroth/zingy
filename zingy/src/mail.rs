//! Emails, through a mail server. See [`Mailer`].

#[cfg(test)]
mod tests;

use crate::{WebError, auth::random_token};
use lettre::{
    Address, Message,
    address::Envelope,
    message::{Mailbox, MultiPart, header::ContentType},
    transport::smtp::{
        self,
        authentication::{Credentials, DEFAULT_MECHANISMS},
        client::{AsyncSmtpConnection, TlsParameters},
        extension::ClientId,
    },
};
use maud::{DOCTYPE, Html, html};
use serde::{Deserialize, Serialize};
use std::{fmt, pin::Pin, time::Duration};

/// How long each address of the mail server is tried.
const CONNECT: Duration = Duration::from_secs(20);

/// How long the mail server can take to accept an email. Some examine it first, and giving up
/// too soon would send it twice.
const ACCEPT: Duration = Duration::from_secs(120);

/// How long its goodbye is waited for.
const GOODBYE: Duration = Duration::from_secs(2);

/// How many characters of the subject are sent. The lines of an email can't have more than 998,
/// and a word can't be split.
const SUBJECT_LENGTH: usize = 250;

/// How much is kept of what the mail server says.
const ERROR_LENGTH: usize = 500;

/// How much of it is examined, which takes long with a large email. Only the first half is shown:
/// what must be hidden there may end in the other.
const EXAMINED: usize = 4 * ERROR_LENGTH;

/// What is as long as this and is also in the email has been copied from it, such as a link.
const COPIED: usize = 16;

/// How the connection with the mail server is protected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// Starts without encryption and requires switching to it.
    StartTls,
    /// Encrypted from the start.
    Tls,
    /// Only for a server on this computer or on a trusted network.
    None,
}

/// The mail server and how to sign in.
#[derive(Clone)]
#[non_exhaustive]
pub struct MailSettings {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// The user and the password. It can't be used with [`Security::None`].
    pub login: Option<(String, String)>,
    /// The address that sends the emails, such as `Tasks <tasks@example.com>`.
    pub from: String,
}

impl fmt::Debug for MailSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            host,
            port,
            security,
            login,
            from,
        } = self;
        f.debug_struct("MailSettings")
            .field("host", host)
            .field("port", port)
            .field("security", security)
            // Never the password.
            .field("login", &login.as_ref().map(|(user, _)| (user, "…")))
            .field("from", from)
            .finish()
    }
}

impl MailSettings {
    /// Reads the settings from the environment. It is `None` without `SMTP_HOST`. An empty
    /// variable is the same as none.
    ///
    /// | Variable | |
    /// |---|---|
    /// | `SMTP_HOST` | The mail server |
    /// | `SMTP_FROM` | The address that sends the emails, such as `Tasks <tasks@example.com>` |
    /// | `SMTP_SECURITY` | `starttls`, the default, `tls` or `none`: see [`Security`] |
    /// | `SMTP_PORT` | Defaults to 587, 465 or 25, one for each security |
    /// | `SMTP_USER` and `SMTP_PASSWORD` | Both or neither, and never with `none` |
    ///
    /// It fails if something is missing or not valid, so that it is known when the application
    /// starts and not with the first email.
    pub fn from_env() -> Result<Option<Self>, MailError> {
        Self::read(|name| std::env::var(name).ok())
    }

    /// Like [`Self::from_env`], from another place, with the same names.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, MailError> {
        let var = |name| var(name).filter(|value| !value.is_empty());
        let Some(host) = var("SMTP_HOST") else {
            return Ok(None);
        };
        let (security, default_port) = match var("SMTP_SECURITY").as_deref() {
            None | Some("starttls") => (Security::StartTls, 587),
            Some("tls") => (Security::Tls, 465),
            Some("none") => (Security::None, 25),
            Some(_) => return Err(wrong("SMTP_SECURITY must be starttls, tls or none")),
        };
        let login = match (var("SMTP_USER"), var("SMTP_PASSWORD")) {
            (Some(user), Some(password)) => Some((user, password)),
            (None, None) => None,
            _ => return Err(wrong("set both SMTP_USER and SMTP_PASSWORD, or neither")),
        };
        let port = match var("SMTP_PORT").map(|port| port.parse()) {
            None => default_port,
            Some(Ok(port)) if port != 0 => port,
            Some(_) => return Err(wrong("SMTP_PORT is not a valid port")),
        };
        let from = var("SMTP_FROM")
            .ok_or_else(|| wrong("set SMTP_FROM, the address that sends the emails"))?;
        let settings = Self {
            host,
            port,
            security,
            login,
            from,
        };
        settings.sender()?;
        Ok(Some(settings))
    }

    /// Who sends the emails, if the settings are right.
    fn sender(&self) -> Result<Mailbox, MailError> {
        if self.login.is_some() && self.security == Security::None {
            return Err(wrong(
                "SMTP_SECURITY=none would send the password without encryption",
            ));
        }
        let from = Some(&self.from).filter(|from| !from.contains(char::is_control));
        from.and_then(|from| from.parse().ok()).ok_or_else(|| {
            wrong("SMTP_FROM is not a valid address, such as Tasks <tasks@example.com>")
        })
    }
}

/// An email for one person.
///
/// It can be the content of a job, as [`Mailer::job`] shows. Then all of it stays in the
/// database until it is sent, and longer if it fails, where whoever can read the database sees
/// it: don't put in it anything that must stay secret, such as a password. A link that lets
/// someone in should work for a short time, and only once.
///
/// ```
/// use zingy::Email;
/// use zingy::prelude::*;
///
/// let link = "https://example.com/orders/7";
/// let email = Email::new("ana@example.com", "Your order", format!("It is on its way: {link}"))
///     .html(html! {
///         h1 style="font-size: 20px" { "Your order" }
///         p { a href=(link) { "It is on its way" } }
///     });
/// ```
#[derive(Clone, Serialize, Deserialize)]
#[must_use = "it is only sent by a `Mailer`"]
pub struct Email {
    // The ones waiting in the database must still be read after adding others: with a default.
    to: String,
    subject: String,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    html: Option<String>,
}

impl Email {
    /// `to` is only the address, such as `ana@example.com`. Line breaks in the subject become
    /// spaces, and only its first 250 characters are sent, so it can have what someone wrote.
    ///
    /// An address that isn't valid is an error when it is sent. One with letters outside of
    /// ASCII, such as `ñandú@example.com`, needs a mail server that accepts them (`SMTPUTF8`).
    pub fn new(to: impl Into<String>, subject: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            to: to.into(),
            subject: subject.into(),
            text: text.into(),
            html: None,
        }
    }

    /// The same with format. Whoever can't see it reads the text.
    ///
    /// Give only the content: the page around it is added, unless it starts with
    /// [`DOCTYPE`] or `<html>`. The email doesn't have the styles or the scripts of
    /// your site, so the classes and most of the [`components`](crate::components) don't work in
    /// it. Use simple elements, with their styles in `style`, and complete links, with
    /// `https://`.
    pub fn html(mut self, html: Html) -> Self {
        self.html = Some(html.into_string());
        self
    }

    fn message(&self, from: &Mailbox) -> Result<Message, MailError> {
        let to: Address = (self.to.parse()).map_err(|_| wrong("the address is not valid"))?;
        // A line break would end the subject.
        let subject = self.subject.replace(char::is_control, " ");
        let mut subject = subject.trim().to_owned();
        if let Some((end, _)) = subject.char_indices().nth(SUBJECT_LENGTH) {
            subject.truncate(end);
            subject.push('…');
        }
        let envelope = Envelope::new(Some(from.email.clone()), vec![to.clone()]);
        let mut message = Message::builder()
            .envelope(envelope.map_err(|e| MailError(explain(&e)))?)
            .from(from.clone())
            .to(Mailbox::new(None, to))
            .subject(subject.clone());
        // Without one, some servers take it for spam.
        let domain = from.email.domain();
        if domain.is_ascii() {
            let id = random_token().map_err(|e| MailError(e.to_string()))?;
            message = message.message_id(Some(format!("<{id}@{domain}>")));
        }
        let text = self.text.clone();
        let message = match &self.html {
            None => message.header(ContentType::TEXT_PLAIN).body(text),
            Some(html) => {
                let html = document(&subject, html);
                message.multipart(MultiPart::alternative_plain_html(text, html))
            }
        };
        message.map_err(|e| MailError(explain(&e)))
    }
}

/// Without its content, which is personal.
impl fmt::Debug for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Email").finish_non_exhaustive()
    }
}

/// The whole page: some mail programs guess wrong the letters, or the size on a phone, of a piece.
fn document(subject: &str, html: &str) -> String {
    let start = html.trim_start().as_bytes();
    let starts = |with: &str| {
        let start = start.get(..with.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(with.as_bytes()))
    };
    if starts("<!doctype") || starts("<html") {
        return html.into();
    }
    let page = html! {
        (DOCTYPE)
        html {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (subject) }
            }
            body { (Html::from_already_escaped(html.into())) }
        }
    };
    page.into_string()
}

/// Sends emails through your mail server. All the clones are the same.
///
/// ```no_run
/// use zingy::{Email, Mailer, mail::MailSettings};
///
/// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
/// // From SMTP_HOST, SMTP_FROM, SMTP_USER, SMTP_PASSWORD…
/// let settings = MailSettings::from_env()?.ok_or("set SMTP_HOST")?;
/// let mailer = Mailer::new(&settings)?;
/// mailer.send(&Email::new("ana@example.com", "Welcome", "Hello, Ana.")).await?;
/// # Ok(())
/// # }
/// ```
///
/// [`Self::send`] waits for the mail server and tries only once. So that nobody waits, and the
/// ones that fail are tried again, give them to `Jobs` with [`Self::job`].
///
/// Each email uses a connection of its own.
#[derive(Clone)]
pub struct Mailer {
    from: Mailbox,
    host: String,
    port: u16,
    security: Security,
    /// There is none with [`Security::None`].
    tls: Option<TlsParameters>,
    login: Option<(String, String)>,
    /// The tests can't wait as long as [`ACCEPT`].
    accept: Duration,
}

impl fmt::Debug for Mailer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Mailer")
            .field("from", &self.from.to_string())
            .finish_non_exhaustive()
    }
}

impl Mailer {
    /// It fails if the settings are wrong. It doesn't connect yet: to know whether the mail
    /// server accepts them, send an email.
    pub fn new(settings: &MailSettings) -> Result<Self, MailError> {
        let from = settings.sender()?;
        let tls = match settings.security {
            Security::None => None,
            Security::StartTls | Security::Tls => {
                let tls = TlsParameters::new(settings.host.clone());
                Some(tls.map_err(|e| MailError(explain(&e)))?)
            }
        };
        Ok(Self {
            from,
            host: settings.host.clone(),
            port: settings.port,
            security: settings.security,
            tls,
            login: settings.login.clone(),
            accept: ACCEPT,
        })
    }

    /// Sends it now, once, and waits until the mail server accepts it. Whether it arrives after
    /// that, only the person knows.
    ///
    /// It fails if the address isn't valid, or if the mail server refuses the email or takes
    /// more than 2 minutes. If the connection is lost at the very end, the email may have been
    /// sent.
    pub async fn send(&self, email: &Email) -> Result<(), MailError> {
        let message = email.message(&self.from)?;
        match tokio::time::timeout(self.accept, self.give(&message)).await {
            Ok(Ok(mut connection)) => {
                // It has the email: whatever happens now isn't an error.
                let _ = tokio::time::timeout(GOODBYE, connection.abort()).await;
                Ok(())
            }
            Ok(Err(error)) => Err(self.refused(email, &error)),
            Err(_) => Err(wrong("the mail server took too long")),
        }
    }

    /// Not with the transport of lettre: it doesn't limit how long it waits for the server, not
    /// even for the goodbye, when an error would send the email again.
    async fn give(&self, message: &Message) -> Result<AsyncSmtpConnection, smtp::Error> {
        let name = ClientId::default();
        let server = (self.host.as_str(), self.port);
        let tls = self.tls.clone();
        let (at_once, later) = match self.security {
            Security::StartTls => (None, tls),
            Security::Tls | Security::None => (tls, None),
        };
        let connecting =
            AsyncSmtpConnection::connect_tokio1(server, Some(CONNECT), &name, at_once, None);
        let mut connection = connecting.await?;
        if let Some(tls) = later {
            connection.starttls(tls, &name).await?;
        }
        if let Some((user, password)) = &self.login {
            let login = Credentials::new(user.clone(), password.clone());
            connection.auth(DEFAULT_MECHANISMS, &login).await?;
        }
        let content = message.formatted();
        connection.send(message.envelope(), &content).await?;
        Ok(connection)
    }

    /// What the server says, without what it repeats of the email or of the login.
    fn refused(&self, email: &Email, error: &smtp::Error) -> MailError {
        use std::error::Error;
        let reason = error.source().map(ToString::to_string).unwrap_or_default();
        let text = match error.status() {
            Some(code) => format!("the mail server answered {code}: {reason}"),
            None if error.is_client() => reason,
            None => explain(error),
        };
        let user = email.to.rsplit_once('@').map_or("", |(user, _)| user);
        let without_tag = user.split('+').next().unwrap_or_default();
        let mut whole = vec![&*email.to, user, without_tag, email.subject.trim()];
        // Short numbers would be found inside the codes, such as 5.1.1.
        whole.retain(|text| text.len() > 3 || text.contains(|c: char| !c.is_ascii_digit()));
        let mut login = Vec::new();
        if let Some((user, password)) = &self.login {
            let both = format!("\0{user}\0{password}");
            login = vec![user.clone(), password.clone()];
            login.extend([user, password, &both].map(|text| base64(text)));
        }
        whole.extend(login.iter().map(String::as_str));
        // The links of the HTML are written there in another way.
        let html = email.html.as_deref().unwrap_or_default();
        let html = html.replace("&amp;", "&");
        let mut copied = vec![email.subject.as_str(), &email.text, &html];
        copied.extend(login.iter().map(String::as_str));
        MailError(without(&text, &whole, &copied.join("\n")))
    }

    /// The function for `Jobs::on`, which keeps the emails in the database until they are sent.
    /// It is there with the feature `jobs` and the one of your database.
    ///
    #[cfg_attr(
        all(
            feature = "jobs",
            any(feature = "postgres", feature = "mysql", feature = "sqlserver")
        ),
        doc = "```no_run"
    )]
    #[cfg_attr(
        not(all(
            feature = "jobs",
            any(feature = "postgres", feature = "mysql", feature = "sqlserver")
        )),
        doc = "```ignore"
    )]
    /// use zingy::{Database, Email, Jobs, Mailer, WebError};
    ///
    /// async fn run(db: Database, mailer: Mailer) -> Result<(), WebError> {
    ///     let jobs = Jobs::new(db).on("email", mailer.job());
    ///     jobs.prepare().await?;
    ///     let running = jobs.start();
    ///     welcome(&jobs).await?;
    ///     // … serve your application, and at the end:
    ///     running.stop().await;
    ///     Ok(())
    /// }
    ///
    /// async fn welcome(jobs: &Jobs) -> Result<(), WebError> {
    ///     let email = Email::new("ana@example.com", "Welcome", "Hello, Ana.");
    ///     jobs.add("email", &email).await
    /// }
    /// ```
    ///
    /// The ones that fail are tried again during some hours, and then `Jobs::failed` lists them
    /// with the last [`MailError`]. It is rare, but someone may receive the same one twice.
    pub fn job(
        &self,
    ) -> impl Fn(Email) -> Pin<Box<dyn Future<Output = Result<(), MailError>> + Send>>
    + Send
    + Sync
    + 'static {
        let mailer = self.clone();
        move |email| {
            let mailer = mailer.clone();
            Box::pin(async move { mailer.send(&email).await })
        }
    }
}

/// Why an email wasn't sent, or what is wrong in the settings.
///
/// It can go to the log: it has the code and the reason that the mail server gives, such as
/// `the mail server answered 550: 5.1.1 … no such user`, without the address, the subject and the
/// links of the email, or the login, that some servers repeat.
#[derive(Debug)]
pub struct MailError(String);

impl fmt::Display for MailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MailError {}

impl From<MailError> for WebError {
    fn from(error: MailError) -> Self {
        Self::Internal(error.0)
    }
}

fn wrong(text: &str) -> MailError {
    MailError(text.into())
}

/// An error with its causes: the first one alone says little.
fn explain(error: &dyn std::error::Error) -> String {
    let causes = std::iter::successors(error.source(), |cause| cause.source());
    causes.fold(error.to_string(), |text, cause| {
        let cause = cause.to_string();
        if text.contains(&cause) {
            text
        } else {
            format!("{text}: {cause}")
        }
    })
}

/// The text with `…` instead of any address, of the `whole` ones, in any case, and of what is
/// also in `copied`.
fn without(text: &str, whole: &[&str], copied: &str) -> String {
    let clean = |c: char| if c.is_control() { ' ' } else { c };
    let text: Vec<char> = text.chars().map(clean).take(EXAMINED).collect();
    let mut hidden = vec![false; text.len()];

    let ends = |c: &char| c.is_whitespace() || "<>()[]{}\"',;:".contains(*c);
    let mut start = 0;
    for word in text.split(ends) {
        if word.contains(&'@') {
            hidden[start..start + word.len()].fill(true);
        }
        start += word.len() + 1;
    }

    let same = |a: &char, b: &char| a.to_lowercase().eq(b.to_lowercase());
    let in_word = |at: Option<&char>| at.is_some_and(|c| c.is_alphanumeric());
    for secret in whole.iter().filter(|secret| !secret.is_empty()) {
        let secret: Vec<char> = secret.chars().map(clean).collect();
        for (start, found) in text.windows(secret.len()).enumerate() {
            let end = start + secret.len();
            let alone = !in_word(text[..start].last()) && !in_word(text.get(end));
            if alone && found.iter().zip(&secret).all(|(a, b)| same(a, b)) {
                hidden[start..end].fill(true);
            }
        }
    }

    for (start, found) in text.windows(COPIED).enumerate() {
        let spaces = found.iter().any(|c| c.is_whitespace());
        if !spaces && copied.contains(&found.iter().collect::<String>()) {
            hidden[start..start + COPIED].fill(true);
        }
    }

    let mut shown = String::new();
    for (i, c) in text.iter().enumerate().take(EXAMINED / 2) {
        if !hidden[i] {
            shown.push(*c);
        } else if i == 0 || !hidden[i - 1] {
            shown.push('…');
        }
    }
    shown.chars().take(ERROR_LENGTH).collect()
}

/// As the login travels.
fn base64(text: &str) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let encode = |bytes: &[u8]| {
        let byte = |i: usize| u32::from(bytes.get(i).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        [0, 1, 2, 3].map(|i| {
            let letter = LETTERS[(bits >> (18 - 6 * i)) as usize & 63];
            if i <= bytes.len() { letter.into() } else { '=' }
        })
    };
    text.as_bytes().chunks(3).flat_map(encode).collect()
}
