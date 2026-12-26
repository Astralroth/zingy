//! What is announced, told to every copy of the application through the database.
//!
//! The table has a row for each event, with a number that grows each time that it is announced.
//! Every copy reads all of it now and then, and tells its pages if it isn't the same as before.
//! There is no list of announcements, so it doesn't matter in which order they are saved, nor how
//! long someone has been away: whoever reads the table knows everything.
//!
//! The numbers are the same in every copy: a page that moves to another one doesn't reload for it.

#[cfg(test)]
mod tests;

use super::Events;
use crate::{
    Database, Migrations, WebError,
    migrations::Sql,
    statements::{
        self, Pooled,
        Value::{Number, Text},
        change, limited, millis,
    },
};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};
use tokio::{
    sync::{Notify, oneshot, watch},
    task::JoinHandle,
    time::{Instant, sleep, timeout},
};

/// How often it looks for what the other copies have announced.
const LOOK: Duration = Duration::from_secs(1);

/// How long it waits before trying again when the database fails.
const RETRY: Duration = Duration::from_secs(5);

/// How long an answer of the database is waited for.
const ANSWER: Duration = Duration::from_secs(5);

/// How long a response waits for its numbers. It has already done its work.
const NUMBERS: Duration = Duration::from_secs(2);

/// How long an event is kept without being announced. A page that has been away for longer
/// doesn't know that it happened.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// How often the ones that are older are deleted.
const CLEAN: Duration = Duration::from_secs(24 * 60 * 60);

const TABLE: Sql = Sql {
    postgres: "CREATE TABLE zingy_live (
        event  VARCHAR(200) PRIMARY KEY,
        number BIGINT NOT NULL
    )",
    mysql: "CREATE TABLE zingy_live (
        event  VARCHAR(200) PRIMARY KEY,
        number BIGINT NOT NULL
    ) ENGINE = InnoDB CHARACTER SET utf8mb4 COLLATE utf8mb4_bin",
    // An emoji takes two places in its texts, so they are twice as long.
    sqlserver: "CREATE TABLE zingy_live (
        event  NVARCHAR(400) COLLATE Latin1_General_BIN2 PRIMARY KEY,
        number BIGINT NOT NULL
    )",
};

/// The tests can't wait this long.
#[derive(Clone, Copy)]
pub(super) struct Timing {
    look: Duration,
    retry: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            look: LOOK,
            retry: RETRY,
        }
    }
}

#[derive(Clone)]
pub(super) struct Shared(Arc<Inner>);

struct Inner {
    db: Database,
    timing: Timing,
    /// What the pages of this copy know. `None` while nobody reads the table.
    events: watch::Sender<Option<Events>>,
    state: Mutex<State>,
    /// There is something to save.
    announced: Notify,
}

#[derive(Default)]
struct State {
    /// What hasn't been saved yet: for each event, who announced it, in order.
    waiting: BTreeMap<String, Vec<Announcer>>,
    /// Some of it is being saved right now.
    saving: bool,
    /// What saves and reads. It only exists while there is something to do.
    task: Option<JoinHandle<()>>,
    /// The database failed the last time.
    broken: bool,
    cleaned: Option<Instant>,
}

/// Who wants to know the number of what they announced, if anyone.
type Announcer = Option<oneshot::Sender<u64>>;

impl State {
    fn is_saving(&self) -> bool {
        self.saving || !self.waiting.is_empty()
    }
}

impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Shared")
    }
}

impl Shared {
    /// It tells the pages through `events`.
    pub(super) fn new(db: Database, events: watch::Sender<Option<Events>>, timing: Timing) -> Self {
        Self(Arc::new(Inner {
            db,
            timing,
            events,
            state: Mutex::default(),
            announced: Notify::new(),
        }))
    }

    pub(super) async fn prepare(&self) -> Result<(), WebError> {
        Migrations::of_zingy("live", &[("001_live", TABLE)])
            .run(&self.0.db)
            .await
    }

    pub(super) async fn finish(&self) {
        let saved = async {
            while self.0.state().is_saving() {
                sleep(Duration::from_millis(10)).await;
            }
        };
        if timeout(ANSWER, saved).await.is_err() {
            tracing::warn!("the other copies won't know the last changes: the database fails");
        }
    }

    pub(super) fn announce(&self, event: &str) {
        self.add(event, None);
        self.start();
    }

    /// Announces them and waits for their numbers. None, if the database fails.
    pub(super) async fn numbers(&self, events: &[String]) -> Vec<u64> {
        let mut answers = Vec::new();
        for event in events {
            let (announcer, answer) = oneshot::channel();
            self.add(event, Some(announcer));
            answers.push(answer);
        }
        self.start();
        let numbers = async {
            let mut numbers = Vec::new();
            for answer in answers {
                numbers.push(answer.await.ok()?);
            }
            Some(numbers)
        };
        // Without them, the page that made the change also reloads it.
        let numbers = timeout(NUMBERS, numbers).await;
        numbers.ok().flatten().unwrap_or_default()
    }

    fn add(&self, event: &str, announcer: Announcer) {
        if !(1..=200).contains(&event.chars().count())
            || event.contains(|c: char| c.is_whitespace() || c.is_control())
        {
            tracing::error!("{event:?} can't be announced: it isn't a valid name for an event");
            return;
        }
        let mut state = self.0.state();
        let broken = state.broken;
        let waiting = state.waiting.entry(event.into()).or_default();
        // While the database fails nobody waits for it, and one is enough.
        if !broken {
            waiting.push(announcer);
        } else if waiting.is_empty() {
            waiting.push(None);
        }
    }

    /// Whoever listens has to do it before calling this.
    pub(super) fn start(&self) {
        let mut state = self.0.state();
        if state.task.as_ref().is_none_or(JoinHandle::is_finished) {
            state.saving = false;
            state.task = Some(tokio::spawn(self.0.clone().work()));
        } else {
            self.0.announced.notify_one();
        }
    }
}

impl Inner {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Saves and reads, one thing after another: what it reads is never older than what this copy
    /// has saved.
    async fn work(self: Arc<Self>) {
        let mut look = Instant::now();
        while !self.is_done() {
            let mut result = self.save().await;
            if result.is_ok() && Instant::now() >= look && self.events.receiver_count() > 0 {
                result = self.read().await;
                look = Instant::now() + self.timing.look;
            }
            let broken = result.is_err();
            let before = std::mem::replace(&mut self.state().broken, broken);
            match result {
                // Once, and not each time that it tries.
                Err(error) if !before => tracing::error!(
                    "the live updates can't use the database, and keep trying: {error}"
                ),
                Ok(()) if before => tracing::info!("the live updates can use the database again"),
                _ => {}
            }
            if broken {
                sleep(self.timing.retry).await;
                look = Instant::now();
            } else if !self.is_done_saving() {
                tokio::select! {
                    () = self.announced.notified() => {}
                    () = tokio::time::sleep_until(look) => {}
                }
            }
        }
    }

    /// Nobody listens: once everything is saved, there is nothing to wait for.
    fn is_done_saving(&self) -> bool {
        !self.state().is_saving() && self.events.receiver_count() == 0
    }

    /// Whether there is nothing to save and nobody listens. Whoever comes later starts it again:
    /// they need the lock for it.
    fn is_done(&self) -> bool {
        let mut state = self.state();
        if state.is_saving() || self.events.receiver_count() > 0 {
            return false;
        }
        state.task = None;
        // It will be old when someone listens again.
        self.events.send_replace(None);
        true
    }

    async fn save(&self) -> Result<(), WebError> {
        let mut waiting = {
            let mut state = self.state();
            let waiting = std::mem::take(&mut state.waiting);
            state.saving = !waiting.is_empty();
            waiting
        };
        let mut result = Ok(());
        while let Some((event, announcers)) = waiting.pop_first() {
            match limited(ANSWER, raise(&self.db, &event, announcers.len())).await {
                Ok(last) => self.tell(event, announcers, last),
                Err(error) => {
                    waiting.insert(event, Vec::new());
                    result = Err(error);
                    break;
                }
            }
        }
        let mut state = self.state();
        state.saving = false;
        // Nobody waits for the ones that are left: without their channel, they know it at once.
        for event in waiting.into_keys() {
            match state.waiting.entry(event) {
                Entry::Vacant(entry) => drop(entry.insert(vec![None])),
                Entry::Occupied(mut entry) => entry.get_mut().insert(0, None),
            }
        }
        result
    }

    /// Each announcement has its own number, up to this last one: whoever made one of the others
    /// has to notice that something else has changed since.
    fn tell(&self, event: String, announcers: Vec<Announcer>, last: u64) {
        self.events.send_if_modified(|events| {
            let Some(events) = events else {
                return false;
            };
            events.insert(event, last);
            true
        });
        for (before, announcer) in (0..).zip(announcers.into_iter().rev()) {
            if let Some(announcer) = announcer {
                // Maybe they no longer wait.
                let _ = announcer.send(last - before);
            }
        }
    }

    async fn read(&self) -> Result<(), WebError> {
        let cleaned = self.state().cleaned;
        if cleaned.is_none_or(|last| last.elapsed() >= CLEAN) {
            limited(ANSWER, forget(&self.db, KEPT)).await?;
            self.state().cleaned = Some(Instant::now());
        }
        let now = limited(ANSWER, all(&self.db)).await?;
        self.events.send_if_modified(|events| {
            let changed = events.as_ref() != Some(&now);
            *events = Some(now);
            changed
        });
        Ok(())
    }
}

/// Announces an event so many times, and returns its last number.
///
/// It is the current moment, so that it doesn't start again if the event had been forgotten, but
/// always higher than the one before, even if the clock goes back.
async fn raise(db: &Database, event: &str, times: usize) -> Result<u64, WebError> {
    let sql = match db {
        #[cfg(feature = "postgres")]
        Database::Postgres(_) => {
            "INSERT INTO zingy_live AS live (event, number) VALUES (@P1, {now})
             ON CONFLICT (event) DO UPDATE
             SET number = GREATEST(live.number + @P2, excluded.number)
             RETURNING number"
        }
        #[cfg(feature = "mysql")]
        Database::MySql(_) => {
            "INSERT INTO zingy_live (event, number) VALUES (@P1, LAST_INSERT_ID({now}))
             ON DUPLICATE KEY UPDATE number = LAST_INSERT_ID(GREATEST(number + @P2, {now}))"
        }
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(_) => {
            "MERGE zingy_live WITH (HOLDLOCK) AS live
             USING (SELECT @P1 AS event, @P2 AS times, {now} AS moment) AS new
             ON live.event = new.event
             WHEN MATCHED THEN UPDATE SET number =
                 CASE WHEN live.number + new.times > new.moment THEN live.number + new.times
                      ELSE new.moment END
             WHEN NOT MATCHED THEN INSERT (event, number) VALUES (new.event, new.moment)
             OUTPUT inserted.number AS number;"
        }
    };
    let values = [Text(event), Number(times as i64)];
    let number = statements::number(db, sql, &values).await?;
    Ok(number.unsigned_abs())
}

async fn all(db: &Database) -> Result<Events, WebError> {
    let mut pooled = Pooled::get(db).await?;
    let sql = "SELECT event, number FROM zingy_live";
    let rows = pooled.connection().rows(sql, &[]).await;
    let read = |row: &statements::Row| {
        let number = row.number("number")?.unsigned_abs();
        Ok((row.text("event")?, number))
    };
    let events = rows.and_then(|rows| rows.iter().map(read).collect());
    events.map_err(WebError::Internal)
}

async fn forget(db: &Database, age: Duration) -> Result<(), WebError> {
    let sql = "DELETE FROM zingy_live WHERE number < {now} - @P1";
    change(db, sql, &[Number(millis(age))]).await.map(drop)
}
