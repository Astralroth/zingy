//! Emails, through a mail server. See [`Mailer`].

use crate::WebError;
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart, header::ContentType},
    transport::smtp::{
        authentication::Credentials,
        client::{Tls, TlsParameters},
    },
};
use maud::Html;
use serde::{Deserialize, Serialize};
use std::{fmt, pin::Pin, time::Duration};

type Transport = AsyncSmtpTransport<Tokio1Executor>;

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
pub struct MailSettings {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub login: Option<(String, String)>,
    /// Such as `Tasks <tasks@example.com>`.
    pub from: String,
}

impl MailSettings {
    /// Reads the variables `SMTP_HOST`, `SMTP_PORT`, `SMTP_SECURITY` (`starttls`, `tls` or
    /// `none`), `SMTP_USER`, `SMTP_PASSWORD` and `SMTP_FROM`. It is `None` without `SMTP_HOST`.
    pub fn from_env() -> Result<Option<Self>, MailError> {
        Self::read(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
    }

    /// Like [`Self::from_env`], from another place.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, MailError> {
        let Some(host) = var("SMTP_HOST") else {
            return Ok(None);
        };
        let (security, default_port) = match var("SMTP_SECURITY").as_deref() {
            None | Some("starttls") => (Security::StartTls, 587),
            Some("tls") => (Security::Tls, 465),
            Some("none") => (Security::None, 25),
            Some(_) => return Err("SMTP_SECURITY must be starttls, tls or none".into()),
        };
        let login = match (var("SMTP_USER"), var("SMTP_PASSWORD")) {
            (Some(user), Some(password)) => Some((user, password)),
            (None, None) => None,
            _ => return Err("set both SMTP_USER and SMTP_PASSWORD, or neither".into()),
        };
        let port = var("SMTP_PORT").map(|p| p.parse()).transpose();
        Ok(Some(Self {
            host,
            port: port
                .map_err(|_| "SMTP_PORT is not a valid port")?
                .unwrap_or(default_port),
            security,
            login,
            from: var("SMTP_FROM").ok_or("set SMTP_FROM, the address that sends the emails")?,
        }))
    }
}

/// An email for one person. It can be the content of a job.
#[derive(Clone, Serialize, Deserialize)]
pub struct Email {
    to: String,
    subject: String,
    text: String,
    html: Option<String>,
}

impl Email {
    pub fn new(to: impl Into<String>, subject: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            to: to.into(),
            subject: subject.into(),
            text: text.into(),
            html: None,
        }
    }

    /// The same with format. Who can't see it reads the text.
    pub fn html(mut self, html: Html) -> Self {
        self.html = Some(html.into_string());
        self
    }
}

/// Sends emails. All the clones are the same.
#[derive(Clone)]
pub struct Mailer {
    from: Mailbox,
    transport: Transport,
}

impl Mailer {
    /// It fails if the settings are wrong. It doesn't connect yet.
    pub fn new(settings: &MailSettings) -> Result<Self, MailError> {
        if settings.login.is_some() && settings.security == Security::None {
            return Err("without encryption, the password of the mail server would be seen".into());
        }
        let host = &settings.host;
        let tls = || TlsParameters::new(host.clone()).map_err(|e| MailError(explain(&e)));
        let mut transport = Transport::builder_dangerous(host)
            .port(settings.port)
            .timeout(Some(Duration::from_secs(20)))
            .tls(match settings.security {
                Security::StartTls => Tls::Required(tls()?),
                Security::Tls => Tls::Wrapper(tls()?),
                Security::None => Tls::None,
            });
        if let Some((user, password)) = &settings.login {
            transport = transport.credentials(Credentials::new(user.clone(), password.clone()));
        }
        let from = settings.from.parse();
        Ok(Self {
            from: from.map_err(|_| "the address that sends the emails is not valid")?,
            transport: transport.build(),
        })
    }

    /// Sends it now, once, and waits until the mail server accepts it.
    pub async fn send(&self, email: &Email) -> Result<(), MailError> {
        let to = email.to.parse().map_err(|_| "the address is not valid")?;
        let message = Message::builder()
            .from(self.from.clone())
            .to(Mailbox::new(None, to))
            // A line break would end the subject.
            .subject(email.subject.replace(char::is_control, " "));
        let message = match &email.html {
            None => message
                .header(ContentType::TEXT_PLAIN)
                .body(email.text.clone()),
            Some(html) => message.multipart(MultiPart::alternative_plain_html(
                email.text.clone(),
                html.clone(),
            )),
        };
        let message = message.map_err(|e| MailError(explain(&e)))?;
        let sent = self.transport.send(message).await;
        sent.map(drop).map_err(|e| MailError(explain(&e)))
    }

    /// The function for [`Jobs::on`](crate::Jobs), which keeps them until they are sent:
    /// `jobs.on("email", mailer.job())`, and then `jobs.add("email", &email).await?`.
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
#[derive(Debug)]
pub struct MailError(String);

impl fmt::Display for MailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MailError {}

impl From<&str> for MailError {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl From<MailError> for WebError {
    fn from(error: MailError) -> Self {
        Self::Internal(error.0)
    }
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
