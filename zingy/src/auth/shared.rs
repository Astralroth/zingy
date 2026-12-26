//! A limit on attempts that every copy of the application counts together.

#[cfg(test)]
mod tests;

use super::digest;
use crate::{
    Database, Migrations, WebError,
    migrations::Sql,
    statements::{
        self,
        Value::{Number, Text},
        change, limited, millis,
    },
};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU8, Ordering::SeqCst},
    },
    time::Duration,
};
use tokio::{sync::Semaphore, time::Instant};

/// How long an answer of the database is waited for.
const ANSWER: Duration = Duration::from_secs(5);

/// How long this copy says no by itself. Short, because another copy can clear them meanwhile.
const BLOCKED: Duration = Duration::from_secs(5);

/// How many are deleted at once: with more, SQL Server would lock the whole table.
const BATCH: u64 = 1000;

/// An attack keeps a few connections at most, and not the whole pool.
static ASKING: Semaphore = Semaphore::const_new(4);

const TABLE: Sql = Sql {
    postgres: "CREATE TABLE zingy_attempts (
        digest  VARCHAR(64) PRIMARY KEY,
        tried   BIGINT NOT NULL,
        ends_at BIGINT NOT NULL
    );
    CREATE INDEX zingy_attempts_ends ON zingy_attempts (ends_at);",
    // In one statement, so that it can't be left half done.
    mysql: "CREATE TABLE zingy_attempts (
        digest  VARCHAR(64) PRIMARY KEY,
        tried   BIGINT NOT NULL,
        ends_at BIGINT NOT NULL,
        INDEX zingy_attempts_ends (ends_at)
    ) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_bin",
    sqlserver: "CREATE TABLE zingy_attempts (
        digest  NVARCHAR(64) COLLATE Latin1_General_BIN2 PRIMARY KEY,
        tried   BIGINT NOT NULL,
        ends_at BIGINT NOT NULL
    );
    CREATE INDEX zingy_attempts_ends ON zingy_attempts (ends_at);",
};

/// Like [`Attempts`](super::Attempts), but counted in the database, for all the copies of the
/// application together.
///
/// ```no_run
/// use std::time::Duration;
/// use zingy::{Database, WebError, auth::SharedAttempts};
///
/// async fn prepare(db: Database) -> Result<SharedAttempts, WebError> {
///     // The name tells it apart from your other limits.
///     let codes = SharedAttempts::new(db, "codes", 5, Duration::from_secs(15 * 60));
///     codes.prepare().await?;
///     Ok(codes)
/// }
///
/// async fn check(codes: &SharedAttempts, phone: &str) -> Result<(), WebError> {
///     if !codes.allow(phone).await? {
///         return Err(WebError::Forbidden);
///     }
///     // …
///     Ok(())
/// }
/// ```
///
/// If the database doesn't answer in 5 seconds, it is an error, and not a permission: otherwise,
/// anyone could try without limit meanwhile.
///
/// Whoever goes over the limit is remembered in memory for 5 seconds, so that insisting doesn't
/// load the database. If another copy calls [`Self::clear`] meanwhile, this one takes that long
/// to know.
///
/// # What it keeps
///
/// The table `zingy_attempts` has the SHA-256 digest of each key, and not the key. Whoever reads
/// it can still check whether a certain email is there, and find out the addresses by trying all
/// of them. Each one is deleted after its time ends, before as long again has passed. If every
/// copy is closed, the last ones wait for the next attempts.
#[derive(Clone)]
pub struct SharedAttempts {
    db: Database,
    name: Arc<str>,
    max: u32,
    window: Duration,
    /// Until when it says no without asking.
    blocked: Arc<Mutex<HashMap<String, Instant>>>,
    /// Whether something is going to delete the ones that have ended: one of these.
    cleaning: Arc<AtomicU8>,
}

const IDLE: u8 = 0;
/// It will delete all that there are.
const CLEANING: u8 = 1;
/// There are newer ones, which will end after that.
const CLEANING_TWICE: u8 = 2;

impl SharedAttempts {
    const MAX_BLOCKED: usize = 10_000;

    /// Allows `max` attempts per key in each `window`. The ones with the same name are the same
    /// limit.
    pub fn new(db: Database, name: impl Into<Arc<str>>, max: u32, window: Duration) -> Self {
        Self {
            db,
            name: name.into(),
            max,
            window,
            blocked: Arc::default(),
            cleaning: Arc::default(),
        }
    }

    /// Creates the table `zingy_attempts`, if it isn't there. Call it when the application starts.
    pub async fn prepare(&self) -> Result<(), WebError> {
        Migrations::of_zingy("attempts", &[("001_attempts", TABLE)])
            .run(&self.db)
            .await
    }

    /// Counts an attempt and says whether it can go ahead.
    pub async fn allow(&self, key: &str) -> Result<bool, WebError> {
        let key = self.digest(key);
        if self.is_blocked(&key) {
            return Ok(false);
        }
        let tried = async {
            let permit = ASKING.acquire().await;
            let _permit = permit.map_err(|e| WebError::Internal(e.to_string()))?;
            // While it waited, others may have reached the limit.
            if self.is_blocked(&key) {
                return Ok(None);
            }
            count(&self.db, &key, self.window).await.map(Some)
        };
        let tried = limited(ANSWER, tried).await?;
        let Some(tried) = tried else {
            return Ok(false);
        };
        self.clean_later();
        let allowed = tried <= i64::from(self.max);
        if !allowed {
            self.block(key);
        }
        Ok(allowed)
    }

    /// Forgets the attempts, after a successful one.
    pub async fn clear(&self, key: &str) -> Result<(), WebError> {
        let key = self.digest(key);
        self.blocked().remove(&key);
        let sql = "DELETE FROM zingy_attempts WHERE digest = @P1";
        let deleted = async { change(&self.db, sql, &[Text(&key)]).await };
        limited(ANSWER, deleted).await.map(drop)
    }

    fn digest(&self, key: &str) -> String {
        // With its length, the name can't be taken for the start of the key.
        let digest = digest(&format!("{} {} {key}", self.name.len(), self.name));
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    fn blocked(&self) -> MutexGuard<'_, HashMap<String, Instant>> {
        self.blocked.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_blocked(&self, key: &str) -> bool {
        let blocked = self.blocked();
        blocked.get(key).is_some_and(|end| Instant::now() < *end)
    }

    fn block(&self, key: String) {
        let mut blocked = self.blocked();
        let now = Instant::now();
        if blocked.len() >= Self::MAX_BLOCKED {
            blocked.retain(|_, end| now < *end);
        }
        // Without a place it is only slower: the database still says no.
        if blocked.len() < Self::MAX_BLOCKED {
            blocked.insert(key, now + BLOCKED.min(self.window));
        }
    }

    /// Deletes the ones that end, once in each window and only while there are some.
    fn clean_later(&self) {
        if self.cleaning.swap(CLEANING_TWICE, SeqCst) != IDLE {
            return;
        }
        let limit = self.clone();
        tokio::spawn(async move {
            loop {
                limit.cleaning.store(CLEANING, SeqCst);
                tokio::time::sleep(limit.window + Duration::from_millis(100)).await;
                limit.blocked().retain(|_, end| Instant::now() < *end);
                if let Err(error) = clean(&limit.db).await {
                    // The next attempts try again.
                    tracing::warn!("the attempts that have ended can't be deleted: {error}");
                }
                let idle = (limit.cleaning).compare_exchange(CLEANING, IDLE, SeqCst, SeqCst);
                if idle.is_ok() {
                    return;
                }
            }
        });
    }
}

/// Counts one more, and returns how many there are.
async fn count(db: &Database, digest: &str, window: Duration) -> Result<i64, WebError> {
    let sql = match db {
        #[cfg(feature = "postgres")]
        Database::Postgres(_) => {
            "INSERT INTO zingy_attempts AS old (digest, tried, ends_at)
             VALUES (@P1, 1, {now} + @P2)
             ON CONFLICT (digest) DO UPDATE
             SET tried = CASE WHEN old.ends_at <= {now} THEN 1 ELSE old.tried + 1 END,
                 ends_at = CASE WHEN old.ends_at <= {now} THEN excluded.ends_at
                                ELSE old.ends_at END
             RETURNING tried AS number"
        }
        // It changes the columns in order: the first one still sees the other as it was.
        #[cfg(feature = "mysql")]
        Database::MySql(_) => {
            "INSERT INTO zingy_attempts (digest, tried, ends_at)
             VALUES (@P1, LAST_INSERT_ID(1), {now} + @P2)
             ON DUPLICATE KEY UPDATE
                 tried = LAST_INSERT_ID(IF(ends_at <= {now}, 1, tried + 1)),
                 ends_at = IF(ends_at <= {now}, VALUES(ends_at), ends_at)"
        }
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(_) => {
            "MERGE zingy_attempts WITH (HOLDLOCK) AS old
             USING (SELECT @P1 AS digest, {now} AS moment, @P2 AS lasts) AS new
             ON old.digest = new.digest
             WHEN MATCHED THEN UPDATE SET
                 tried = CASE WHEN old.ends_at <= new.moment THEN 1 ELSE old.tried + 1 END,
                 ends_at = CASE WHEN old.ends_at <= new.moment THEN new.moment + new.lasts
                                ELSE old.ends_at END
             WHEN NOT MATCHED THEN INSERT (digest, tried, ends_at)
                 VALUES (new.digest, 1, new.moment + new.lasts)
             OUTPUT inserted.tried AS number;"
        }
    };
    statements::number(db, sql, &[Text(digest), Number(millis(window))]).await
}

async fn clean(db: &Database) -> Result<(), WebError> {
    let sql = match db {
        // Both conditions: one of them can have started again meanwhile.
        #[cfg(feature = "postgres")]
        Database::Postgres(_) => format!(
            "DELETE FROM zingy_attempts WHERE ends_at <= {{now}} AND digest IN
             (SELECT digest FROM zingy_attempts WHERE ends_at <= {{now}} LIMIT {BATCH})"
        ),
        #[cfg(feature = "mysql")]
        Database::MySql(_) => {
            format!("DELETE FROM zingy_attempts WHERE ends_at <= {{now}} LIMIT {BATCH}")
        }
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(_) => {
            format!("DELETE TOP ({BATCH}) FROM zingy_attempts WHERE ends_at <= {{now}}")
        }
    };
    while change(db, &sql, &[]).await? >= BATCH {}
    Ok(())
}
