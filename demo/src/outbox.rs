//! Emails that wait to be sent, so that nobody waits for the mail server.

use crate::data::Database;
use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::task::JoinSet;
use zingy::{
    Email, Jobs, Mailer, WebError,
    jobs::{Running, Transaction},
};

/// Pauses before trying again without a database.
const RETRIES: [Duration; 2] = [Duration::from_secs(10), Duration::from_secs(60)];

/// The name of the jobs. The ones that are waiting have it: don't change it.
const JOB: &str = "email";

#[derive(Clone)]
pub enum Outbox {
    /// In the database, where they survive a restart.
    Kept(Jobs),
    /// With the sample data there is no database: closing discards what is left.
    InMemory(Mailer, Tasks),
}

/// The ones being sent without a database.
#[derive(Clone, Default)]
pub struct Tasks(Arc<Mutex<JoinSet<()>>>);

impl Tasks {
    fn lock(&self) -> MutexGuard<'_, JoinSet<()>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Outbox {
    /// Nothing is sent from the database until [`Self::start`].
    pub async fn new(db: &Database, mailer: Mailer) -> Result<Self, WebError> {
        let Some(db) = db.for_zingy() else {
            return Ok(Self::InMemory(mailer, Tasks::default()));
        };
        let jobs = Jobs::new(db).on(JOB, mailer.job());
        jobs.prepare().await?;
        Ok(Self::Kept(jobs))
    }

    pub fn start(&self) -> Sending {
        match self {
            Self::Kept(jobs) => Sending::Kept(jobs.start()),
            Self::InMemory(_, tasks) => Sending::InMemory(tasks.clone()),
        }
    }

    pub async fn add(&self, email: Email) -> Result<(), WebError> {
        match self {
            Self::Kept(jobs) => jobs.add(JOB, &email).await,
            Self::InMemory(mailer, tasks) => {
                let mut tasks = tasks.lock();
                // Forgets the ones that have ended.
                while tasks.try_join_next().is_some() {}
                tasks.spawn(send(mailer.clone(), email));
                Ok(())
            }
        }
    }

    /// Adds it only if the rest of the transaction is saved.
    pub async fn add_within<'a>(
        &'a self,
        transaction: impl Into<Transaction<'a>>,
        email: Email,
    ) -> Result<(), WebError> {
        match self {
            Self::Kept(jobs) => jobs.add(JOB, &email).within(transaction).await,
            Self::InMemory(..) => self.add(email).await,
        }
    }
}

async fn send(mailer: Mailer, email: Email) {
    let mut retries = RETRIES.into_iter();
    while let Err(error) = mailer.send(&email).await {
        let Some(pause) = retries.next() else {
            tracing::error!("email not sent: {error}");
            break;
        };
        tokio::time::sleep(pause).await;
    }
}

/// The emails being sent, until [`Self::stop`].
#[must_use = "the ones in the database stop when it is gone"]
pub enum Sending {
    Kept(Running),
    InMemory(Tasks),
}

impl Sending {
    /// Waits a little for the ones being sent. The system doesn't let programs take long to
    /// close.
    pub async fn stop(self) {
        let stop = async {
            match self {
                Self::Kept(running) => running.stop().await,
                Self::InMemory(tasks) => {
                    let mut tasks = std::mem::take(&mut *tasks.lock());
                    while tasks.join_next().await.is_some() {}
                }
            }
        };
        if tokio::time::timeout(Duration::from_secs(5), stop)
            .await
            .is_err()
        {
            tracing::warn!("closing without waiting for the emails being sent");
        }
    }
}
