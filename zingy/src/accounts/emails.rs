//! The emails of the accounts, sent in the background: the links to choose a password, and what
//! happens to an account.

use super::{Account, AccountTexts, Accounts, Emails, News, SecondStepTexts, hex, store};
use crate::{Email, Jobs, Mailer, WebError};
use maud::html;
use serde::{Deserialize, Serialize};
use std::{
    pin::Pin,
    sync::{Arc, PoisonError, RwLock},
};

/// What its jobs are called.
const JOB: &str = "zingy password";
/// Apart, so that an older copy of the application leaves them for the others.
const NEWS_JOB: &str = "zingy account news";

/// The content of a job. The link isn't there: whoever reads the table could use it.
#[derive(Deserialize)]
#[serde(untagged)]
enum To {
    Id(i64),
    /// As someone typed it. Whether it has an account is only looked for later, so that the
    /// answer doesn't depend on it.
    Email(String),
}

#[derive(Serialize, Deserialize)]
struct Told {
    account: i64,
    news: News,
}

type Texts = (AccountTexts, SecondStepTexts);

pub(super) struct Sender {
    jobs: Jobs,
    /// The ones of the jobs, which can change after giving them their functions.
    texts: Arc<RwLock<Texts>>,
}

impl Sender {
    pub(super) fn new(accounts: &Accounts, jobs: &Jobs, mailer: Mailer) -> Self {
        let step = accounts.0.second_step.as_ref();
        let step = step.map(|step| step.own_texts().clone());
        let texts = (accounts.0.texts.clone(), step.unwrap_or_default());
        let texts = Arc::new(RwLock::new(texts));
        let now = {
            let (accounts, texts) = (accounts.clone(), texts.clone());
            move || {
                let texts = texts.read().unwrap_or_else(PoisonError::into_inner);
                (accounts.clone(), mailer.clone(), texts.clone())
            }
        };
        let links = now.clone();
        let jobs = jobs
            .clone()
            .on(JOB, move |to: To| {
                let (accounts, mailer, texts) = links();
                async move { send_link(&accounts, &mailer, &texts.0, to).await }
            })
            .on(NEWS_JOB, move |told: Told| {
                let (accounts, mailer, texts) = now();
                async move { send_news(&accounts, &mailer, &texts, told).await }
            });
        Self { jobs, texts }
    }
}

impl Emails for Sender {
    fn add(
        &self,
        to: serde_json::Value,
    ) -> Pin<Box<dyn Future<Output = Result<(), WebError>> + Send + '_>> {
        self.jobs.add(JOB, &to).into_future()
    }

    fn tell(
        &self,
        account: i64,
        news: News,
    ) -> Pin<Box<dyn Future<Output = Result<(), WebError>> + Send + '_>> {
        let told = Told { account, news };
        self.jobs.add(NEWS_JOB, &told).into_future()
    }

    fn set_texts(&self, texts: &AccountTexts, step: Option<&SecondStepTexts>) {
        let mut current = self.texts.write().unwrap_or_else(PoisonError::into_inner);
        current.0 = texts.clone();
        if let Some(step) = step {
            current.1 = step.clone();
        }
    }
}

async fn send_link(
    accounts: &Accounts,
    mailer: &Mailer,
    texts: &AccountTexts,
    to: To,
) -> Result<(), WebError> {
    let db = &accounts.0.db;
    let id = match to {
        To::Id(id) => Some(id),
        To::Email(email) => store::find(db, &email)
            .await?
            .map(|(account, _)| account.id),
    };
    let token = match id {
        Some(id) => accounts.new_link(id).await?,
        None => None,
    };
    let Some(token) = token else {
        tracing::info!("no link to choose a password was sent: there is no active account");
        return Ok(());
    };
    // Its email is read after creating the link. If it changes later, the link stops working, so
    // the previous address never receives one that works.
    let Some(account) = store::link_account(db, &hex(&token)).await? else {
        // Another link has just replaced it, or the account has changed.
        return Ok(());
    };
    let found = store::find(db, &account.email).await?;
    let invited = found.is_some_and(|(_, hash)| hash.is_empty());
    let link = accounts.link(&token);
    let texts = if invited {
        [&texts.invitation_subject, &texts.invitation]
    } else {
        [&texts.forgotten_subject, &texts.forgotten]
    };
    send(accounts, mailer, texts, &account, &link).await?;
    tracing::info!("{} was sent a link to choose a password", account.actor().0);
    Ok(())
}

async fn send_news(
    accounts: &Accounts,
    mailer: &Mailer,
    (own, step): &Texts,
    Told { account, news }: Told,
) -> Result<(), WebError> {
    let account = store::get(&accounts.0.db, account).await?;
    let Some(account) = account.filter(|account| account.active) else {
        return Ok(());
    };
    let texts = match news {
        News::Password => [&own.changed_subject, &own.changed_email],
        News::StepOn => [&step.on_subject, &step.on_email],
        News::StepOff => [&step.off_subject, &step.off_email],
        News::StepRemoved => [&step.removed_subject, &step.removed_email],
        News::Recovery => [&step.recovery_subject, &step.recovery_email],
    };
    let link = format!("{}/forgot", accounts.0.address);
    send(accounts, mailer, texts, &account, &link).await?;
    tracing::info!("{} was told about {news:?}", account.actor().0);
    Ok(())
}

async fn send(
    accounts: &Accounts,
    mailer: &Mailer,
    texts: [&String; 2],
    account: &Account,
    link: &str,
) -> Result<(), WebError> {
    let email = write(texts, accounts.0.site.name(), account, link);
    mailer.send(&email).await.map_err(|error| {
        // Mail servers often repeat the address, and the error is kept.
        WebError::Internal(error.to_string().replace(&account.email, "…"))
    })
}

fn write([subject, text]: [&String; 2], site: &str, account: &Account, link: &str) -> Email {
    // The name goes last: nothing is looked for in what a person has written.
    let fill = |text: &str| {
        text.replace("{site}", site)
            .replace("{name}", &account.name)
    };
    let html = html! {
        @for paragraph in text.split("\n\n") {
            p {
                @for (n, part) in paragraph.split("{link}").enumerate() {
                    @if n > 0 { a href=(link) { (link) } }
                    (fill(part))
                }
            }
        }
    };
    let text = fill(&text.replace("{link}", link));
    Email::new(&account.email, fill(subject), text).html(html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_each_one_needs() {
        let account = Account {
            id: 1,
            name: "<b>{link}{site}".into(),
            email: "ana@example.com".into(),
            role: "editor".into(),
            active: true,
            version: 1,
            epoch: 1,
        };
        let texts = AccountTexts::default();
        let both = |texts: &AccountTexts| {
            let texts = texts.clone();
            [
                [texts.invitation_subject, texts.invitation],
                [texts.forgotten_subject, texts.forgotten],
            ]
        };
        for ([subject, text], says) in both(&texts)
            .iter()
            .zip(["You have an account", "asked for"])
        {
            let email = write([subject, text], "A & B", &account, "https://a.b/?token=1");
            let email = serde_json::to_value(email).unwrap();
            let part = |name: &str| email[name].as_str().unwrap().to_owned();
            assert_eq!(part("to"), "ana@example.com");
            assert!(part("subject").contains("A & B"));
            let (text, html) = (part("text"), part("html"));
            assert!(text.contains(says) && text.contains("24 hours"), "{text}");
            assert!(text.contains("<b>{link}{site}") && !text.contains("&amp;"));
            assert_eq!(text.matches("https://a.b/?token=1").count(), 1);
            let link = "<a href=\"https://a.b/?token=1\">https://a.b/?token=1</a>";
            assert_eq!(html.matches(link).count(), 1, "{html}");
            assert!(html.contains("&lt;b&gt;{link}{site}") && html.contains("A &amp; B"));
        }

        let _spanish = crate::language::tests::in_spanish();
        let texts = AccountTexts::default();
        for ([subject, text], says) in both(&texts)
            .iter()
            .zip(["Tienes una cuenta", "Alguien pidió"])
        {
            let email = write([subject, text], "A & B", &account, "https://a.b/?token=1");
            let email = serde_json::to_value(email).unwrap();
            let text = email["text"].as_str().unwrap();
            assert!(
                text.starts_with("Hola, <b>") && text.contains(says),
                "{text}"
            );
            assert!(text.contains("\n\nhttps://a.b/?token=1\n\n") && text.contains("24 horas"));
            assert_eq!(email["html"].as_str().unwrap().matches("<p>").count(), 4);
        }
    }
}
