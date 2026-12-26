//! The links to choose a password, sent by email in the background.

use super::{Account, AccountTexts, Accounts, Emails, hex, store};
use crate::{Email, Jobs, Mailer, WebError};
use maud::html;
use serde::Deserialize;
use std::{
    pin::Pin,
    sync::{Arc, PoisonError, RwLock},
};

/// What its jobs are called.
const JOB: &str = "zingy password";

/// The content of a job. The link isn't there: whoever reads the table could use it.
#[derive(Deserialize)]
#[serde(untagged)]
enum To {
    Id(i64),
    /// As someone typed it. Whether it has an account is only looked for later, so that the
    /// answer doesn't depend on it.
    Email(String),
}

pub(super) struct Sender {
    jobs: Jobs,
    /// The ones of the job, which can change after giving it its function.
    texts: Arc<RwLock<AccountTexts>>,
}

impl Sender {
    pub(super) fn new(accounts: &Accounts, jobs: &Jobs, mailer: Mailer) -> Self {
        let texts = Arc::new(RwLock::new(accounts.0.texts.clone()));
        let (accounts, current) = (accounts.clone(), texts.clone());
        let jobs = jobs.clone().on(JOB, move |to: To| {
            let (accounts, mailer) = (accounts.clone(), mailer.clone());
            let texts = current.read().unwrap_or_else(PoisonError::into_inner);
            let texts = texts.clone();
            async move { send(&accounts, &mailer, &texts, to).await }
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

    fn set_texts(&self, texts: &AccountTexts) {
        *self.texts.write().unwrap_or_else(PoisonError::into_inner) = texts.clone();
    }
}

async fn send(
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
    let email = write(texts, invited, accounts.0.site.name(), &account, &link);
    mailer.send(&email).await.map_err(|error| {
        // Mail servers often repeat the address, and the error is kept.
        WebError::Internal(error.to_string().replace(&account.email, "…"))
    })?;
    tracing::info!("{} was sent a link to choose a password", account.actor().0);
    Ok(())
}

fn write(texts: &AccountTexts, invited: bool, site: &str, account: &Account, link: &str) -> Email {
    let (subject, text) = if invited {
        (&texts.invitation_subject, &texts.invitation)
    } else {
        (&texts.forgotten_subject, &texts.forgotten)
    };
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
        for (invited, says) in [(true, "You have an account"), (false, "asked for")] {
            let email = write(&texts, invited, "A & B", &account, "https://a.b/?token=1");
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
        for (invited, says) in [(true, "Tienes una cuenta"), (false, "Alguien pidió")] {
            let email = write(&texts, invited, "A & B", &account, "https://a.b/?token=1");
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
