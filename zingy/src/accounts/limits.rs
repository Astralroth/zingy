//! Where a limit counts its attempts.

use crate::{
    Database, WebError,
    auth::{Attempts, SharedAttempts},
};
use std::time::Duration;

const WINDOW: Duration = Duration::from_secs(15 * 60);

#[derive(Clone)]
pub(super) enum Limit {
    /// The ones of this copy of the application.
    Own(Attempts),
    /// The ones of all the copies.
    Shared(SharedAttempts),
}

impl Limit {
    /// With a database, it is shared. Never change the name: the other copies can have an older
    /// version.
    pub fn new(shared: Option<&Database>, name: &str, max: u32) -> Self {
        Self::every(shared, name, max, WINDOW)
    }

    /// With another window. As the name, the other copies need the same one.
    pub fn every(shared: Option<&Database>, name: &str, max: u32, window: Duration) -> Self {
        match shared {
            Some(db) => {
                let name = format!("zingy accounts {name}");
                Self::Shared(SharedAttempts::new(db.clone(), name, max, window))
            }
            None => Self::Own(Attempts::new(max, window)),
        }
    }

    pub async fn prepare(&self) -> Result<(), WebError> {
        match self {
            Self::Own(_) => Ok(()),
            Self::Shared(attempts) => attempts.prepare().await,
        }
    }

    pub async fn allow(&self, key: &str) -> Result<bool, WebError> {
        match self {
            Self::Own(attempts) => Ok(attempts.allow(key)),
            Self::Shared(attempts) => attempts.allow(key).await,
        }
    }

    pub async fn clear(&self, key: &str) {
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
