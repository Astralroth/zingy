//! Work done in the background, kept in the database so that it survives a restart. See [`Jobs`].

mod store;
#[cfg(test)]
mod tests;

pub use store::Transaction;

use crate::{Database, WebError, auth::random_token};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fmt::Display,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime},
};
use store::{Due, End, Row};
use tokio::{
    sync::{Notify, watch},
    task::{JoinError, JoinHandle, JoinSet},
    time::{Instant, sleep, timeout},
};

/// How long an answer of the database is waited for.
const ANSWER: Duration = Duration::from_secs(15);

/// How often it looks for jobs that no copy knows.
const UNKNOWN: Duration = Duration::from_secs(60 * 60);

/// How much is kept of an error.
const ERROR_LENGTH: usize = 1000;

type Doing = Pin<Box<dyn Future<Output = Result<(), Failure>> + Send>>;

/// Work done in the background: emails, reports, calls to other services.
///
/// It is kept in the database until it is done, so closing the application doesn't lose it.
/// Several copies of the application can share it: each job is done by only one of them.
///
/// ```no_run
/// use axum::{Router, extract::State, routing::post};
/// use serde::{Deserialize, Serialize};
/// use std::time::Duration;
/// use zingy::{Database, Jobs, WebError};
///
/// #[derive(Serialize, Deserialize)]
/// struct Welcome {
///     email: String,
/// }
///
/// async fn send(to: Welcome) -> Result<(), WebError> {
///     // … with your mail server.
///     Ok(())
/// }
///
/// async fn sign_up(State(jobs): State<Jobs>) -> Result<&'static str, WebError> {
///     let email = "ana@example.com".to_owned();
///     jobs.add("welcome", &Welcome { email }).await?;
///     Ok("We have sent you an email")
/// }
///
/// async fn run(db: Database) -> Result<(), Box<dyn std::error::Error>> {
///     let jobs = Jobs::new(db.clone())
///         .on("welcome", send)
///         .every("clean", Duration::from_secs(60 * 60), move || {
///             let db = db.clone();
///             async move { clean(&db).await }
///         });
///     jobs.prepare().await?;
///     let running = jobs.start();
///     let routes = Router::new().route("/sign-up", post(sign_up)).with_state(jobs);
///     let served = zingy::serve(routes, "127.0.0.1:3000").await;
///     // After Ctrl+C: the ones being done finish, and the others wait in the database.
///     running.stop().await;
///     Ok(served?)
/// }
/// # async fn clean(_: &Database) -> Result<(), WebError> { Ok(()) }
/// ```
///
/// # A job can be done more than once
///
/// Each one is done at least once. If the application closes in the middle, or loses the
/// database, it isn't known how far it got, so another copy does it again from the start about
/// a minute later. It is rare, but it will happen, so write each job so that doing it twice
/// does no harm: "set the state to paid" instead of "add 10 to the balance", or note in your
/// tables that it was done and look there first. For an email, it is usually fine that someone
/// receives it twice.
///
/// # When it fails
///
/// If it returns an error or panics, it is done again after 10 seconds, 1 minute, 10 minutes,
/// 1 hour and 6 hours. After that it is kept as failed, with its last error, until someone calls
/// [`Self::retry`] or [`Self::discard`] with what [`Self::failed`] lists. If its content can't be
/// read, because the type has changed, it fails at once. The ones that are done are deleted.
///
/// The error goes to the log and to the database, so don't put personal data in it. The content
/// of a job never goes to the log.
///
/// A job without a function here isn't touched: maybe a newer copy of the application knows it.
/// The log tells about them every hour. If you remove a kind of job, leave for a while a
/// function that does nothing with the ones that were waiting.
///
/// # Time
///
/// What this same copy adds starts at once. What others add, or is for later, in 5 seconds or
/// less. The clock is always the one of the database. A job can take as long as it needs, but
/// one that never ends keeps its place forever: put a limit, such as `tokio::time::timeout`, on
/// what waits for others.
///
/// It needs SQL Server 2016, MySQL 8 or PostgreSQL 9.5, or newer.
///
/// # Clones
///
/// All the clones are the same: a job can add others with a clone made before [`Self::on`].
///
/// ```no_run
/// # use zingy::{Database, Jobs, WebError};
/// # use std::time::Duration;
/// # async fn send(to: String) -> Result<(), WebError> { Ok(()) }
/// # fn jobs(db: Database) {
/// let jobs = Jobs::new(db);
/// let adding = jobs.clone();
/// let day = Duration::from_secs(24 * 60 * 60);
/// let jobs = jobs.on("email", send).every("reminders", day, move || {
///     let jobs = adding.clone();
///     async move { jobs.add("email", "ana@example.com").await }
/// });
/// # }
/// ```
#[derive(Clone)]
pub struct Jobs {
    db: Database,
    handlers: Arc<Mutex<BTreeMap<String, Handler>>>,
    /// Something has been added here.
    added: Arc<Notify>,
    at_once: usize,
    timing: Timing,
}

#[derive(Clone)]
struct Handler {
    run: Arc<dyn Fn(String) -> Doing + Send + Sync>,
    every: Option<Duration>,
}

/// The tests can't wait this long.
#[derive(Clone, Copy)]
pub(crate) struct Timing {
    /// How often it looks for what others have added, or is for later.
    pub look: Duration,
    /// For how long a job is of whoever takes it. While it is being done, it is renewed.
    pub lease: Duration,
    /// Before trying again each time that it fails.
    pub waits: [Duration; 5],
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            look: Duration::from_secs(5),
            lease: Duration::from_secs(60),
            waits: [10, 60, 10 * 60, 60 * 60, 6 * 60 * 60].map(Duration::from_secs),
        }
    }
}

/// Why a job wasn't done.
enum Failure {
    /// Trying again may work.
    Error(String),
    /// It will never work.
    Hopeless(String),
}

impl Jobs {
    pub fn new(db: Database) -> Self {
        Self {
            db,
            handlers: Arc::default(),
            added: Arc::default(),
            at_once: 4,
            timing: Timing::default(),
        }
    }

    /// The function that does the jobs with this name. It receives what was given to
    /// [`Self::add`], which is kept as JSON, and is called again if it returns an error.
    ///
    /// The name is kept with the jobs: if you change it, the ones that are waiting are left
    /// without a function. To use something of yours, such as a pool, clone it each time:
    ///
    /// ```no_run
    /// # use zingy::{Database, Jobs, WebError};
    /// # async fn build(db: &Database, id: i64) -> Result<(), WebError> { Ok(()) }
    /// # fn jobs(db: Database) -> Jobs {
    /// Jobs::new(db.clone()).on("report", move |id: i64| {
    ///     let db = db.clone();
    ///     async move { build(&db, id).await }
    /// })
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// If the name already has one, is empty, is longer than 100 characters, or has spaces
    /// around it or control characters.
    pub fn on<T, F, R, E>(self, name: &str, function: F) -> Self
    where
        T: DeserializeOwned,
        F: Fn(T) -> R + Send + Sync + 'static,
        R: Future<Output = Result<(), E>> + Send + 'static,
        E: Display,
    {
        self.handler(name, None, move |content| {
            let doing = match serde_json::from_str(&content) {
                Ok(content) => Ok(function(content)),
                Err(error) => Err(Failure::Hopeless(unreadable(&error))),
            };
            Box::pin(async move {
                let result = doing?.await;
                result.map_err(|error| Failure::Error(error.to_string()))
            })
        })
    }

    /// The function to call again and again, with this time between one and the next. Only one
    /// copy of the application does it each time. The first time is as soon as it starts, and
    /// restarting doesn't repeat it before its time.
    ///
    /// If it fails, it is tried again like the others, but sooner if its next time comes before,
    /// and it is never left as failed: the log says so, and it goes on.
    ///
    /// For something at a certain time of the day, call it more often and look at the clock, and
    /// at what was already done, in the function.
    ///
    /// # Panics
    ///
    /// Like [`Self::on`].
    pub fn every<F, R, E>(self, name: &str, period: Duration, function: F) -> Self
    where
        F: Fn() -> R + Send + Sync + 'static,
        R: Future<Output = Result<(), E>> + Send + 'static,
        E: Display,
    {
        self.handler(name, Some(period), move |_| {
            let doing = function();
            Box::pin(async move {
                let result = doing.await;
                result.map_err(|error| Failure::Error(error.to_string()))
            })
        })
    }

    fn handler(
        self,
        name: &str,
        every: Option<Duration>,
        run: impl Fn(String) -> Doing + Send + Sync + 'static,
    ) -> Self {
        let valid = (1..=100).contains(&name.chars().count())
            && name.trim() == name
            && !name.contains(char::is_control);
        assert!(valid, "\"{name}\" is not a valid name for a job");
        let run = Arc::new(run);
        let before = self.handlers().insert(name.into(), Handler { run, every });
        assert!(before.is_none(), "two jobs are called \"{name}\"");
        self
    }

    fn handlers(&self) -> MutexGuard<'_, BTreeMap<String, Handler>> {
        self.handlers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// How many are done at the same time in this copy of the application. Defaults to 4. Leave
    /// connections of the pool for everything else.
    pub fn at_once(mut self, count: usize) -> Self {
        self.at_once = count.max(1);
        self
    }

    #[cfg(test)]
    pub(crate) fn timing(mut self, timing: Timing) -> Self {
        self.timing = timing;
        self
    }

    /// Creates the table `zingy_jobs`, if it isn't there. Call it when the application starts,
    /// before [`Self::start`].
    pub async fn prepare(&self) -> Result<(), WebError> {
        store::prepare(&self.db).await
    }

    /// Starts doing them in the background. A copy that only adds jobs doesn't need it.
    pub fn start(&self) -> Running {
        let (stop, stopping) = watch::channel(false);
        let worker = Worker {
            db: self.db.clone(),
            handlers: self.handlers().clone(),
            timing: self.timing,
        };
        let work = Arc::new(worker).work(self.at_once, self.added.clone(), stopping);
        Running {
            stop,
            task: tokio::spawn(work),
        }
    }

    /// Adds a job. With the `await`, it is already saved.
    ///
    /// ```no_run
    /// # use std::time::Duration;
    /// # use zingy::{Jobs, WebError};
    /// # async fn add(jobs: Jobs) -> Result<(), WebError> {
    /// jobs.add("email", "ana@example.com").await?;
    /// // Tomorrow.
    /// jobs.add("email", "ana@example.com").after(Duration::from_secs(24 * 60 * 60)).await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// It fails if no function has that name.
    pub fn add<'a, T: Serialize + ?Sized>(&'a self, name: &'a str, content: &T) -> Adding<'a> {
        Adding {
            jobs: self,
            name,
            content: serde_json::to_string(content)
                .map_err(|error| WebError::Internal(format!("the job \"{name}\": {error}"))),
            due: Due::After(Duration::ZERO),
            within: None,
        }
    }

    /// The ones that failed and won't be tried again, the latest first. Up to 1000.
    pub async fn failed(&self) -> Result<Vec<Failed>, WebError> {
        let rows = store::failed(&self.db).await?;
        let failed = |row: Row| Failed {
            id: row.id,
            name: row.name,
            error: row.text,
            at: SystemTime::UNIX_EPOCH + Duration::from_millis(row.number.unsigned_abs()),
        };
        Ok(rows.into_iter().map(failed).collect())
    }

    /// Does again one that failed, with all its attempts. If it isn't there, or hasn't failed,
    /// it is [`WebError::NotFound`].
    pub async fn retry(&self, id: &str) -> Result<(), WebError> {
        store::retry(&self.db, id).await?;
        self.added.notify_one();
        Ok(())
    }

    /// Deletes one that failed. If it isn't there, or hasn't failed, it is
    /// [`WebError::NotFound`].
    pub async fn discard(&self, id: &str) -> Result<(), WebError> {
        store::discard(&self.db, id).await
    }
}

/// A job that failed.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Failed {
    pub id: String,
    pub name: String,
    /// The last one.
    pub error: String,
    pub at: SystemTime,
}

/// A job about to be added: nothing happens without its `await`.
#[must_use = "it isn't added without `.await`"]
pub struct Adding<'a> {
    jobs: &'a Jobs,
    name: &'a str,
    content: Result<String, WebError>,
    due: Due,
    within: Option<Transaction<'a>>,
}

impl<'a> Adding<'a> {
    /// To be done after this time.
    pub fn after(mut self, wait: Duration) -> Self {
        self.due = Due::After(wait);
        self
    }

    /// To be done at this moment, or at once if it has passed.
    pub fn at(mut self, moment: SystemTime) -> Self {
        let moment = moment.duration_since(SystemTime::UNIX_EPOCH);
        self.due = Due::At(moment.unwrap_or_default());
        self
    }

    /// Adds it in a transaction of yours: the job exists only if the rest is saved. It starts a
    /// few seconds after that, because nobody tells when the transaction ends.
    ///
    #[cfg_attr(feature = "postgres", doc = "```no_run")]
    #[cfg_attr(not(feature = "postgres"), doc = "```ignore")]
    /// # use zingy::Jobs;
    /// # async fn add(pool: sqlx::PgPool, jobs: Jobs) -> Result<(), Box<dyn std::error::Error>> {
    /// let mut transaction = pool.begin().await?;
    /// sqlx::query("INSERT INTO orders (id) VALUES (1)").execute(&mut *transaction).await?;
    /// jobs.add("receipt", &1).within(&mut *transaction).await?;
    /// transaction.commit().await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// With SQL Server it is the client that has run `BEGIN TRANSACTION`: `&mut *client`.
    pub fn within(mut self, transaction: impl Into<Transaction<'a>>) -> Self {
        self.within = Some(transaction.into());
        self
    }

    async fn save(self) -> Result<(), WebError> {
        if !self.jobs.handlers().contains_key(self.name) {
            let error = format!("no function does the jobs called \"{}\"", self.name);
            return Err(WebError::Internal(error));
        }
        let content = self.content?;
        let id = random_token()?;
        let now = self.within.is_none() && matches!(self.due, Due::After(Duration::ZERO));
        let job = [&id, self.name, &content];
        store::add(&self.jobs.db, self.within, job, self.due).await?;
        if now {
            self.jobs.added.notify_one();
        }
        Ok(())
    }
}

impl<'a> IntoFuture for Adding<'a> {
    type Output = Result<(), WebError>;
    type IntoFuture = Pin<Box<dyn Future<Output = Self::Output> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.save())
    }
}

/// The jobs being done in the background, until [`Self::stop`]. Without it, when this value is
/// gone they stop halfway, and are done again a minute later.
#[must_use = "the jobs stop when it is gone"]
pub struct Running {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Running {
    /// Takes no more jobs, and waits until the ones being done finish. The others are left for
    /// other copies, or for the next time that the application starts.
    ///
    /// If one takes too long, asking again, as with another Ctrl+C, stops waiting: it will be
    /// done again. To wait
    /// only for some time: `tokio::time::timeout(limit, running.stop())`.
    pub async fn stop(mut self) {
        self.stop.send_replace(true);
        tokio::select! {
            _ = &mut self.task => {}
            () = crate::asked_to_close() => {
                tracing::warn!("closing without waiting for the jobs: they will be done again");
            }
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // With it go the jobs, which belong to it.
        self.task.abort();
    }
}

struct Worker {
    db: Database,
    handlers: BTreeMap<String, Handler>,
    timing: Timing,
}

impl Worker {
    async fn work(
        self: Arc<Self>,
        at_once: usize,
        added: Arc<Notify>,
        mut stopping: watch::Receiver<bool>,
    ) {
        let mut doing = JoinSet::new();
        let mut repeated = false;
        let mut look_for_unknown = Instant::now();
        let mut broken = false;
        while !*stopping.borrow() {
            // It has already said in the log whatever happened.
            while doing.try_join_next().is_some() {}
            let look = async {
                if !repeated {
                    self.repeat().await?;
                    repeated = true;
                }
                if Instant::now() >= look_for_unknown {
                    self.tell_unknown().await?;
                    look_for_unknown = Instant::now() + UNKNOWN;
                }
                self.take(at_once - doing.len()).await
            };
            match limited(look).await {
                Ok((token, jobs)) => {
                    if broken {
                        tracing::info!("the jobs can use the database again");
                        broken = false;
                    }
                    for job in jobs {
                        doing.spawn(self.clone().attend(job, token.clone()));
                    }
                }
                // Once, and not each time that it tries.
                Err(error) if !broken => {
                    tracing::error!("the jobs can't use the database, and keep trying: {error}");
                    broken = true;
                }
                Err(_) => {}
            }
            let free = doing.len() < at_once;
            tokio::select! {
                _ = stopping.wait_for(|stop| *stop) => {}
                () = added.notified(), if free && !broken => {}
                () = sleep(self.timing.look), if free || broken => {}
                // There is a place for another.
                Some(_) = doing.join_next(), if !broken => {}
            }
        }
        if !doing.is_empty() {
            tracing::info!("waiting for {} jobs to finish", doing.len());
        }
        while doing.join_next().await.is_some() {}
    }

    fn names(&self) -> Vec<&str> {
        self.handlers.keys().map(String::as_str).collect()
    }

    async fn repeat(&self) -> Result<(), WebError> {
        for (name, handler) in &self.handlers {
            if let Some(period) = handler.every {
                store::repeat(&self.db, name, period).await?;
            }
        }
        Ok(())
    }

    async fn tell_unknown(&self) -> Result<(), WebError> {
        for Row { name, number, .. } in store::unknown(&self.db, &self.names()).await? {
            tracing::warn!(
                "{number} jobs called {name:?} are waiting, and this version of the application \
                 has no function for them"
            );
        }
        Ok(())
    }

    async fn take(&self, count: usize) -> Result<(String, Vec<Row>), WebError> {
        let token = random_token()?;
        let lease = self.timing.lease;
        let jobs = store::take(&self.db, &self.names(), count, &token, lease).await?;
        Ok((token, jobs))
    }

    /// Does a job, and saves how it ended.
    async fn attend(self: Arc<Self>, job: Row, token: String) {
        // Only the ones with a function are taken.
        let Some(handler) = self.handlers.get(&job.name) else {
            return;
        };
        let called = format!("the job {} ({})", job.name, job.id);
        let attempt = usize::try_from(job.number).unwrap_or(usize::MAX);
        let attempts = self.timing.waits.len() + 1;
        let result = if attempt > attempts {
            // Maybe it is what ends the application each time.
            Err(Failure::Hopeless(
                "the application closed, or lost the database, every time it was being done".into(),
            ))
        } else {
            match self.run(handler, &job, &token).await {
                Some(result) => result,
                None => {
                    tracing::warn!("{called} was taken by another copy, and it is done again");
                    return;
                }
            }
        };
        let every = handler
            .every
            // Without a pause, it would never stop asking the database.
            .map(|period| period.max(self.timing.look))
            // One added by hand is done only once.
            .filter(|_| job.id.starts_with(store::EVERY));
        let next = |wait, attempts, error| End::Again {
            wait,
            attempts,
            error,
        };
        let end = match result {
            Ok(()) => every.map_or(End::Done, |period| next(period, 0, String::new())),
            Err(failure) => {
                let (error, wait) = match failure {
                    Failure::Error(error) => {
                        (error, self.timing.waits.get(attempt.saturating_sub(1)))
                    }
                    Failure::Hopeless(error) => (error, None),
                };
                let error = in_one_line(&error);
                if let Some(&wait) = wait {
                    let wait = every.map_or(wait, |period| period.min(wait));
                    tracing::warn!(
                        "{called} failed, attempt {attempt} of {attempts}; again in {} s: {error}",
                        wait.as_secs()
                    );
                    next(wait, job.number, error)
                } else {
                    tracing::error!("{called} failed: {error}");
                    match every {
                        Some(period) => next(period, 0, error),
                        None => End::Failed(error),
                    }
                }
            }
        };
        self.save(&called, &job.id, &token, end).await;
    }

    /// Calls the function, and meanwhile keeps the job. `None` if someone else has taken it:
    /// this one is stopped, since it is being done again.
    async fn run(&self, handler: &Handler, job: &Row, token: &str) -> Option<Result<(), Failure>> {
        // In its own task: neither a panic nor something that blocks it stops the renewal. The
        // set, because it ends the task if this one ends.
        let mut task = JoinSet::new();
        let (run, content) = (handler.run.clone(), job.text.clone());
        task.spawn(async move { run(content).await });
        let lease = self.timing.lease;
        let renew = End::Renew(lease);
        loop {
            tokio::select! {
                Some(result) = task.join_next() => {
                    return Some(result.unwrap_or_else(|error| Err(panicked(error))));
                }
                () = sleep(lease / 3) => {}
            }
            let renewed = store::end(&self.db, &job.id, token, &renew);
            // If the database doesn't answer, it goes on: usually nobody else can take it either.
            if let Ok(false) = limited(renewed).await {
                return None;
            }
        }
    }

    /// If the database is down, it tries for a while: otherwise the job would be repeated.
    async fn save(&self, called: &str, id: &str, token: &str, end: End) {
        let limit = Instant::now() + self.timing.lease;
        loop {
            match limited(store::end(&self.db, id, token, &end)).await {
                Ok(true) => return,
                Ok(false) => {
                    tracing::warn!("{called} was taken by another copy, and may be done twice");
                    return;
                }
                Err(error) if Instant::now() >= limit => {
                    tracing::error!(
                        "how {called} ended can't be saved, so it will be done again: {error}"
                    );
                    return;
                }
                Err(_) => sleep(self.timing.look / 5).await,
            }
        }
    }
}

/// A database that never answers would stop everything.
async fn limited<T>(answer: impl Future<Output = Result<T, WebError>>) -> Result<T, WebError> {
    // What the drivers keep while they work is large.
    let answer = timeout(ANSWER, Box::pin(answer)).await;
    answer.unwrap_or_else(|_| Err(WebError::Busy("the database doesn't answer".into())))
}

/// Only where: the rest of what `serde` says can include what was in it.
fn unreadable(error: &serde_json::Error) -> String {
    let text = error.to_string();
    let what = match text
        .strip_prefix("missing field `")
        .and_then(|t| t.split_once('`'))
    {
        Some((field, _)) => format!("it has no \"{field}\""),
        None => format!("at the character {}", error.column()),
    };
    format!("its content can't be read by this version of the application: {what}")
}

fn panicked(error: JoinError) -> Failure {
    let error = match error.try_into_panic() {
        Ok(panic) => {
            let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned());
            let text = text.or_else(|| panic.downcast_ref::<String>().cloned());
            text.map_or_else(|| "panic".into(), |text| format!("panic: {text}"))
        }
        Err(error) => error.to_string(),
    };
    Failure::Error(error)
}

/// Not too long, and without what some databases don't accept in a text.
fn in_one_line(error: &str) -> String {
    let error = error.trim().chars().take(ERROR_LENGTH);
    error
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
