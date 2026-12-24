// With only one database, there is nothing else that it can be.
#![allow(irrefutable_let_patterns)]

use super::*;
use crate::test_database::{self, count, run};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

const SOON: Duration = Duration::from_millis(50);
const HOUR: Duration = Duration::from_secs(60 * 60);

const QUICK: Timing = Timing {
    look: SOON,
    lease: Duration::from_secs(30),
    waits: [SOON; 5],
};

/// How many times each thing was done.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<BTreeMap<String, usize>>>);

impl Seen {
    /// Returns how many times it has been done with this one.
    fn add(&self, what: impl Into<String>) -> usize {
        let mut seen = self.0.lock().unwrap();
        let times = seen.entry(what.into()).or_default();
        *times += 1;
        *times
    }

    fn times(&self, what: &str) -> usize {
        self.0.lock().unwrap().get(what).copied().unwrap_or(0)
    }

    fn all(&self) -> Vec<usize> {
        self.0.lock().unwrap().values().copied().collect()
    }
}

/// A copy of the application.
fn copy(db: &Database, timing: Timing) -> Jobs {
    Jobs::new(db.clone()).timing(timing)
}

/// One whose jobs called `job` only note their content.
fn noting(db: &Database, timing: Timing, seen: &Seen) -> Jobs {
    let seen = seen.clone();
    copy(db, timing).on("job", move |what: String| {
        seen.add(what);
        async { Ok::<_, String>(()) }
    })
}

async fn until<F: Future<Output = bool>>(what: &str, done: impl Fn() -> F) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done().await {
        assert!(Instant::now() < end, "never: {what}");
        sleep(Duration::from_millis(20)).await;
    }
}

async fn until_empty(db: &Database) {
    until("no jobs left", || async {
        count(db, "zingy_jobs").await == 0
    })
    .await;
}

async fn until_failed(jobs: &Jobs, total: usize) -> Vec<Failed> {
    let failed = || async { jobs.failed().await.unwrap() };
    until("the failed ones", || async {
        failed().await.len() == total
    })
    .await;
    failed().await
}

async fn passes_everything(db: Database) {
    starts_before_its_table_is_there(&db).await;
    copy(&db, QUICK).prepare().await.unwrap();
    does_each_one_once(&db).await;
    notices_at_once_what_it_adds(&db).await;
    takes_what_a_dead_copy_left(&db).await;
    keeps_what_takes_long(&db).await;
    tries_again(&db).await;
    respects_what_it_does_not_understand(&db).await;
    waits_for_the_moment(&db).await;
    finishes_before_stopping(&db).await;
    keeps_any_text(&db).await;
    repeats(&db).await;
    survives_without_its_table(&db).await;
}

/// The same as a database that is down for a while.
async fn starts_before_its_table_is_there(db: &Database) {
    let seen = Seen::default();
    let jobs = noting(db, QUICK, &seen);
    let running = jobs.start();
    assert!(jobs.add("job", "a").await.is_err());
    sleep(SOON * 4).await;
    jobs.prepare().await.unwrap();
    jobs.add("job", "a").await.unwrap();
    until_empty(db).await;
    assert_eq!(seen.times("a"), 1);
    running.stop().await;
}

async fn does_each_one_once(db: &Database) {
    let seen = Seen::default();
    let copies = [noting(db, QUICK, &seen), noting(db, QUICK, &seen)];
    let running = copies.each_ref().map(Jobs::start);
    let adding = copies.clone().map(|jobs| async move {
        for _ in 0..100 {
            let what = random_token().unwrap();
            jobs.add("job", &what).await.unwrap();
        }
    });
    let [one, other] = adding;
    tokio::join!(one, other);
    until_empty(db).await;
    assert_eq!(seen.all(), [1; 200]);
    for running in running {
        running.stop().await;
    }

    // All waiting from the start, so that both want the same ones.
    let seen = Seen::default();
    let copies = [noting(db, QUICK, &seen), noting(db, QUICK, &seen)];
    for i in 0..100 {
        copies[0].add("job", &i.to_string()).await.unwrap();
    }
    let running = copies.each_ref().map(Jobs::start);
    until_empty(db).await;
    assert_eq!(seen.all(), [1; 100]);
    for running in running {
        running.stop().await;
    }
}

async fn notices_at_once_what_it_adds(db: &Database) {
    let seen = Seen::default();
    let slow = Timing {
        look: HOUR,
        ..QUICK
    };
    let jobs = noting(db, slow, &seen);
    let running = jobs.start();
    // So that it is already waiting.
    sleep(SOON * 4).await;
    // More than the ones it does at once.
    for i in 0..10 {
        jobs.add("job", &i.to_string()).await.unwrap();
    }
    until_empty(db).await;
    assert_eq!(seen.all(), [1; 10]);
    running.stop().await;
}

async fn takes_what_a_dead_copy_left(db: &Database) {
    let seen = Seen::default();
    let short = Timing {
        lease: Duration::from_secs(2),
        ..QUICK
    };
    let started = seen.clone();
    let dying = copy(db, short).on("job", move |what: String| {
        started.add(format!("{what} started"));
        std::future::pending::<Result<(), String>>()
    });
    let running = dying.start();
    dying.add("job", "a").await.unwrap();
    until("it starts", || async { seen.times("a started") == 1 }).await;

    let other = noting(db, short, &seen).start();
    // While the first one lives, it is still its own.
    sleep(short.lease + SOON * 4).await;
    assert_eq!(seen.times("a"), 0);
    drop(running);
    until_empty(db).await;
    assert_eq!((seen.times("a started"), seen.times("a")), (1, 1));
    other.stop().await;

    // One that has never been finished isn't tried forever.
    let jobs = noting(db, short, &seen);
    jobs.add("job", "deadly").await.unwrap();
    run(db, "UPDATE zingy_jobs SET attempts = 6").await;
    let running = jobs.start();
    let failed = until_failed(&jobs, 1).await;
    assert!(failed[0].error.contains("closed"), "{failed:?}");
    assert_eq!(seen.times("deadly"), 0);
    jobs.discard(&failed[0].id).await.unwrap();
    running.stop().await;
}

async fn keeps_what_takes_long(db: &Database) {
    let seen = Seen::default();
    let short = Timing {
        lease: Duration::from_secs(1),
        ..QUICK
    };
    let long = || {
        let seen = seen.clone();
        copy(db, short).on("long", move |(): ()| {
            seen.add("long");
            async {
                sleep(Duration::from_secs(3)).await;
                Ok::<_, String>(())
            }
        })
    };
    let copies = [long(), long()];
    let running = copies.each_ref().map(Jobs::start);
    copies[0].add("long", &()).await.unwrap();
    until_empty(db).await;
    assert_eq!(seen.times("long"), 1);
    for running in running {
        running.stop().await;
    }
}

async fn tries_again(db: &Database) {
    let seen = Seen::default();
    let (one, two) = (seen.clone(), seen.clone());
    let jobs = copy(db, QUICK)
        .on("fails", move |until: usize| {
            let times = one.add("fails");
            async move {
                if times < until {
                    return Err(format!("línea 1\n\0 'dos' 🦀 {}", "x".repeat(5000)));
                }
                Ok(())
            }
        })
        .on("panics", move |what: String| {
            two.add("panics");
            async move {
                assert!(what.is_empty(), "it was {}", "bad");
                Ok::<_, String>(())
            }
        });
    let running = jobs.start();
    jobs.add("fails", &3).await.unwrap();
    until_empty(db).await;
    assert_eq!(seen.times("fails"), 3);

    // Now it needs 7 more, and gives up after 6.
    jobs.add("fails", &10).await.unwrap();
    let before = SystemTime::now() - HOUR;
    let failed = until_failed(&jobs, 1).await;
    assert_eq!(seen.times("fails"), 9);
    let Failed {
        id,
        name,
        error,
        at,
    } = &failed[0];
    assert_eq!(name, "fails");
    assert!(error.starts_with("línea 1   'dos' 🦀 xxx"), "{error}");
    assert_eq!(error.chars().count(), 1000);
    assert!(*at > before && *at < SystemTime::now() + HOUR);
    sleep(SOON * 4).await;
    assert_eq!(seen.times("fails"), 9);
    jobs.retry(id).await.unwrap();
    until_empty(db).await;
    assert_eq!(seen.times("fails"), 10);
    for id in [id, "", "'; DROP TABLE zingy_jobs; --"] {
        assert!(matches!(jobs.retry(id).await, Err(WebError::NotFound)));
        assert!(matches!(jobs.discard(id).await, Err(WebError::NotFound)));
    }

    // It doesn't take the others with it.
    jobs.add("panics", "secret").await.unwrap();
    let failed = until_failed(&jobs, 1).await;
    assert_eq!(failed[0].error, "panic: it was bad");
    assert_eq!(seen.times("panics"), 6);
    jobs.add("panics", "").await.unwrap();
    until("only the failed one is left", || async {
        count(db, "zingy_jobs").await == 1
    })
    .await;
    jobs.discard(&failed[0].id).await.unwrap();
    assert_eq!(count(db, "zingy_jobs").await, 0);
    running.stop().await;
}

async fn respects_what_it_does_not_understand(db: &Database) {
    let seen = Seen::default();
    let jobs = noting(db, QUICK, &seen);
    assert!(jobs.add("newer", "a").await.is_err());
    let newer = copy(db, QUICK)
        .on("newer", async |_: String| Ok::<_, String>(()))
        .on("job", async |_: BTreeMap<String, String>| {
            Ok::<_, String>(())
        });
    // More than the ones it does at once, and before the ones it knows.
    for _ in 0..10 {
        newer.add("newer", "a").await.unwrap();
    }
    let content = BTreeMap::from([("secret", "text")]);
    newer.add("job", &content).await.unwrap();
    jobs.add("job", "known").await.unwrap();
    let unknown = store::unknown(db, &["job"]).await.unwrap();
    assert_eq!((unknown[0].name.as_str(), unknown[0].number), ("newer", 10));
    assert_eq!(store::unknown(db, &[]).await.unwrap().len(), 2);

    let running = jobs.start();
    let failed = until_failed(&jobs, 1).await;
    assert!(failed[0].error.contains("can't be read"), "{failed:?}");
    assert!(!failed[0].error.contains("secret"), "{failed:?}");
    until("the known one", || async { seen.times("known") == 1 }).await;
    running.stop().await;
    let waiting = "zingy_jobs WHERE name = 'newer' AND attempts = 0 AND failed_at = 0";
    assert_eq!(count(db, waiting).await, 10);

    // Once there is someone who can.
    newer.retry(&failed[0].id).await.unwrap();
    let running = newer.start();
    until_empty(db).await;
    running.stop().await;
}

async fn waits_for_the_moment(db: &Database) {
    let seen = Seen::default();
    let jobs = noting(db, QUICK, &seen);
    let running = jobs.start();
    let start = Instant::now();
    let later = Duration::from_millis(1500);
    let add = |what| jobs.add("job", what);
    add("later").after(later).await.unwrap();
    add("never").after(Duration::MAX).await.unwrap();
    let tomorrow = SystemTime::now() + HOUR * 24;
    add("tomorrow").at(tomorrow).await.unwrap();
    add("past").at(SystemTime::now() - HOUR).await.unwrap();
    add("oldest")
        .at(SystemTime::UNIX_EPOCH - HOUR)
        .await
        .unwrap();
    until("the past", || async {
        seen.times("past") + seen.times("oldest") == 2
    })
    .await;
    until("later", || async { seen.times("later") == 1 }).await;
    assert!(start.elapsed() >= later);
    sleep(SOON * 4).await;
    assert_eq!(seen.all().len(), 3);
    running.stop().await;
    run(db, "DELETE FROM zingy_jobs WHERE attempts = 0").await;
    assert_eq!(count(db, "zingy_jobs").await, 0);
}

async fn finishes_before_stopping(db: &Database) {
    let seen = Seen::default();
    let one = seen.clone();
    let jobs = copy(db, QUICK).at_once(1).on("slow", move |what: String| {
        let seen = one.clone();
        async move {
            seen.add("started");
            sleep(Duration::from_millis(500)).await;
            seen.add(what);
            Ok::<_, String>(())
        }
    });
    jobs.add("slow", "done").await.unwrap();
    jobs.add("slow", "done").await.unwrap();
    let running = jobs.start();
    until("it starts", || async { seen.times("started") == 1 }).await;
    running.stop().await;
    assert_eq!((seen.times("started"), seen.times("done")), (1, 1));
    // The other one is as it was.
    assert_eq!(count(db, "zingy_jobs").await, 1);
    assert_eq!(count(db, "zingy_jobs WHERE attempts = 0").await, 1);
    let running = jobs.start();
    until_empty(db).await;
    running.stop().await;
    assert_eq!(seen.times("done"), 2);
}

async fn keeps_any_text(db: &Database) {
    let seen = Seen::default();
    let name = "ñandú 🦀 'x' \"y\"; --";
    let long = "ñ🦀'\"\\ ".repeat(100_000);
    let texts = ["", " ", "\0\n\t", "' OR 1=1 --", "@P1 {now} $1 ?", &long];
    let one = seen.clone();
    let jobs = copy(db, QUICK).on(name, move |what: String| {
        one.add(what);
        async { Ok::<_, String>(()) }
    });
    for text in texts {
        jobs.add(name, text).await.unwrap();
    }
    let running = jobs.start();
    until_empty(db).await;
    for text in texts {
        let short: String = text.chars().take(20).collect();
        assert_eq!(seen.times(text), 1, "{short:?}");
    }
    running.stop().await;
}

async fn repeats(db: &Database) {
    let seen = Seen::default();
    let working = Arc::new(AtomicUsize::new(0));
    let every = |period| {
        let (seen, working) = (seen.clone(), working.clone());
        copy(db, QUICK).every("tick", period, move || {
            let (seen, working) = (seen.clone(), working.clone());
            async move {
                assert_eq!(working.fetch_add(1, SeqCst), 0, "two at once");
                let times = seen.add("tick");
                sleep(SOON).await;
                working.fetch_sub(1, SeqCst);
                // Well only once, at its last attempt.
                if times == 6 { Ok(()) } else { Err("no") }
            }
        })
    };
    let copies = [every(HOUR), every(HOUR)];
    let running = copies.each_ref().map(Jobs::start);
    until("it is done", || async { seen.times("tick") == 6 }).await;
    until("it waits", || async {
        count(db, "zingy_jobs WHERE taken_by = ''").await == 1
    })
    .await;
    sleep(SOON * 4).await;
    assert_eq!(seen.times("tick"), 6);
    for running in running {
        running.stop().await;
    }

    // Starting again doesn't repeat it, unless it is now more often.
    let running = every(HOUR).start();
    sleep(SOON * 6).await;
    assert_eq!(seen.times("tick"), 6);
    running.stop().await;
    let running = [every(SOON), every(SOON)];
    let running = running.each_ref().map(Jobs::start);
    // More than its attempts: an error doesn't end it.
    until("more often", || async { seen.times("tick") >= 15 }).await;
    for running in running {
        running.stop().await;
    }
    assert_eq!(count(db, "zingy_jobs").await, 1);
    // Nobody misses it.
    assert!(store::unknown(db, &[]).await.unwrap().is_empty());
    run(db, "DELETE FROM zingy_jobs").await;
}

/// The database is lost while it is being done, and comes back.
async fn survives_without_its_table(db: &Database) {
    async fn rename(db: &Database, from: &str, to: &str) {
        let sql = match db {
            #[cfg(feature = "sqlserver")]
            Database::SqlServer(_) => format!("EXEC sp_rename '{from}', '{to}'"),
            #[allow(unreachable_patterns)] // With only SQL Server.
            _ => format!("ALTER TABLE {from} RENAME TO {to}"),
        };
        run(db, &sql).await;
    }
    let seen = Seen::default();
    let (one, other) = (seen.clone(), db.clone());
    let jobs = copy(db, QUICK).on("job", move |what: String| {
        let (seen, db) = (one.clone(), other.clone());
        async move {
            if seen.add(what) == 1 {
                rename(&db, "zingy_jobs", "away").await;
                seen.add("lost");
            }
            Ok::<_, String>(())
        }
    });
    let running = jobs.start();
    jobs.add("job", "a").await.unwrap();
    until("the table is lost", || async { seen.times("lost") == 1 }).await;
    sleep(SOON * 6).await;
    rename(db, "away", "zingy_jobs").await;
    until_empty(db).await;
    assert_eq!(seen.times("a"), 1);
    running.stop().await;
}

#[cfg(feature = "postgres")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn postgres() {
    test_database::postgres("jobs", async |db| {
        passes_everything(db.clone()).await;
        let Database::Postgres(pool) = &db else {
            unreachable!()
        };
        let jobs = noting(&db, QUICK, &Seen::default());
        for save in [false, true] {
            let mut transaction = pool.begin().await.unwrap();
            let adding = jobs.add("job", "a").within(&mut *transaction);
            adding.await.unwrap();
            if save {
                transaction.commit().await.unwrap();
            } else {
                transaction.rollback().await.unwrap();
            }
            assert_eq!(count(&db, "zingy_jobs").await, i64::from(save));
        }
    })
    .await;
}

#[cfg(feature = "mysql")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MySQL"]
async fn mysql() {
    test_database::mysql("jobs", async |db| {
        passes_everything(db.clone()).await;
        let Database::MySql(pool) = &db else {
            unreachable!()
        };
        let jobs = noting(&db, QUICK, &Seen::default());
        for save in [false, true] {
            let mut transaction = pool.begin().await.unwrap();
            let adding = jobs.add("job", "a").within(&mut *transaction);
            adding.await.unwrap();
            if save {
                transaction.commit().await.unwrap();
            } else {
                transaction.rollback().await.unwrap();
            }
            assert_eq!(count(&db, "zingy_jobs").await, i64::from(save));
        }
    })
    .await;
}

#[cfg(feature = "sqlserver")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs SQL Server"]
async fn sql_server() {
    test_database::sql_server("jobs", async |db| {
        passes_everything(db.clone()).await;
        let Database::SqlServer(pool) = &db else {
            unreachable!()
        };
        let jobs = noting(&db, QUICK, &Seen::default());
        for (end, left) in [("ROLLBACK", 0), ("COMMIT", 1)] {
            let mut client = pool.get().await.unwrap();
            client.execute("BEGIN TRANSACTION", &[]).await.unwrap();
            let adding = jobs.add("job", "a").within(&mut *client);
            adding.await.unwrap();
            client.execute(end, &[]).await.unwrap();
            assert_eq!(count(&db, "zingy_jobs").await, left);
        }
        run(&db, "DELETE FROM zingy_jobs").await;

        // As Azure has it, and many others.
        let sql = "ALTER DATABASE CURRENT SET READ_COMMITTED_SNAPSHOT ON WITH ROLLBACK IMMEDIATE";
        run(&db, sql).await;
        does_each_one_once(&db).await;
    })
    .await;
}

#[test]
fn an_error_tells_no_content() {
    #[derive(Debug, serde::Deserialize)]
    #[allow(dead_code)]
    struct Person {
        email: String,
        age: u8,
    }
    let error = |text| unreadable(&serde_json::from_str::<Person>(text).unwrap_err());
    let missing = error(r#"{"age": 3}"#);
    assert!(missing.contains("no \"email\""), "{missing}");
    for text in [
        r#"{"email": 1, "age": "secret"}"#,
        r#""secret""#,
        "secret",
        "",
    ] {
        let error = error(text);
        assert!(!error.contains("secret"), "{error}");
        assert!(error.contains("at the character"), "{error}");
    }
}
