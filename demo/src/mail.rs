//! Emails, sent in the background so that nobody waits for the mail server.

use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, header::ContentType},
    transport::smtp::{
        authentication::Credentials,
        client::{Tls, TlsParameters},
    },
};
use std::time::Duration;
use tokio::{sync::mpsc, task::JoinHandle};

type Transport = AsyncSmtpTransport<Tokio1Executor>;

/// How many can wait to be sent.
const QUEUE: usize = 1000;
/// Pauses before trying again when the mail server fails.
const RETRIES: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(60)];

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
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub security: Security,
    pub login: Option<(String, String)>,
    /// Such as `Zingy <zingy@example.com>`.
    pub from: String,
}

impl Settings {
    /// Reads the `SMTP_*` variables. Returns `None` when `SMTP_HOST` is not set.
    pub fn from_env() -> Result<Option<Self>, String> {
        Self::read(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
    }

    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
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
        if login.is_some() && security == Security::None {
            return Err("SMTP_SECURITY=none would send the password without encryption".into());
        }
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

    fn transport(&self) -> Result<Transport, String> {
        let tls = || TlsParameters::new(self.host.clone()).map_err(|e| e.to_string());
        let mut transport = Transport::builder_dangerous(&self.host)
            .port(self.port)
            .timeout(Some(Duration::from_secs(20)))
            .tls(match self.security {
                Security::StartTls => Tls::Required(tls()?),
                Security::Tls => Tls::Wrapper(tls()?),
                Security::None => Tls::None,
            });
        if let Some((user, password)) = &self.login {
            transport = transport.credentials(Credentials::new(user.clone(), password.clone()));
        }
        Ok(transport.build())
    }

    fn sender(&self) -> Result<Mailbox, String> {
        self.from
            .parse()
            .map_err(|_| "SMTP_FROM is not a valid address".into())
    }

    /// Sends one now and says what fails, to check the settings.
    pub async fn send_test(&self, to: &str) -> Result<(), String> {
        let text = "Zingy can send emails with these settings.";
        let message = message(self.sender()?, to, "Zingy: test email", text)?;
        self.transport()?
            .send(message)
            .await
            .map(drop)
            .map_err(|e| explain(&e))
    }
}

fn message(from: Mailbox, to: &str, subject: &str, text: &str) -> Result<Message, String> {
    let to = to.parse().map_err(|_| "the address is not valid")?;
    Message::builder()
        .from(from)
        .to(Mailbox::new(None, to))
        // A line break would end the subject.
        .subject(subject.replace(char::is_control, " "))
        .header(ContentType::TEXT_PLAIN)
        .body(text.to_owned())
        .map_err(|e| e.to_string())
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

#[derive(Clone)]
pub struct Mailer {
    from: Mailbox,
    queue: mpsc::Sender<Message>,
}

impl Mailer {
    /// Also returns the task that sends them, which ends after the last one once
    /// every `Mailer` is gone.
    pub fn start(settings: &Settings) -> Result<(Self, JoinHandle<()>), String> {
        let (queue, waiting) = mpsc::channel(QUEUE);
        let task = tokio::spawn(deliver(settings.transport()?, waiting));
        Ok((
            Self {
                from: settings.sender()?,
                queue,
            },
            task,
        ))
    }

    /// Queues an email. If it can't, only the log says so: the action that caused it
    /// is already done.
    pub fn send(&self, to: &str, subject: &str, text: &str) {
        let queued = message(self.from.clone(), to, subject, text)
            .and_then(|message| self.queue.try_send(message).map_err(|e| e.to_string()));
        if let Err(error) = queued {
            tracing::error!("email not sent: {error}");
        }
    }
}

async fn deliver(transport: Transport, mut waiting: mpsc::Receiver<Message>) {
    while let Some(message) = waiting.recv().await {
        let mut retries = RETRIES.into_iter();
        while let Err(error) = transport.send(message.clone()).await {
            let pause = retries.next().filter(|_| !error.is_permanent());
            let Some(pause) = pause else {
                tracing::error!("email not sent: {}", explain(&error));
                break;
            };
            tokio::time::sleep(pause).await;
        }
    }
}
