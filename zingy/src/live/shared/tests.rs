use super::*;
use crate::{
    Actions, Live,
    test_database::{self, count, run},
};
use axum::{
    Router,
    body::{Body, BodyDataStream},
    http::Request,
    routing::post,
};
use futures_util::StreamExt;
use std::collections::BTreeSet;
use tower::ServiceExt;

const SOON: Duration = Duration::from_millis(50);
const HOUR: Duration = Duration::from_secs(60 * 60);

const QUICK: Timing = Timing {
    look: SOON,
    retry: SOON,
};

/// One that only knows what it announces itself.
const DEAF: Timing = Timing {
    look: HOUR,
    retry: SOON,
};

/// A copy of the application.
fn copy(db: &Database, timing: Timing) -> Live {
    Live::with(db.clone(), timing)
}

/// A page open in one of them.
struct Page(BodyDataStream);

impl Page {
    fn open(live: &Live) -> Self {
        Self(live.listen().into_body().into_data_stream())
    }

    async fn hears(&mut self) -> Events {
        let heard = self.hears_in(Duration::from_secs(30)).await;
        heard.expect("it hears nothing")
    }

    async fn hears_in(&mut self, limit: Duration) -> Option<Events> {
        let data = timeout(limit, self.0.next()).await.ok()??;
        let data = String::from_utf8(data.unwrap().into()).unwrap();
        Some(serde_json::from_str(data.trim().strip_prefix("data: ").unwrap()).unwrap())
    }

    async fn until(&mut self, done: impl Fn(&Events) -> bool) -> Events {
        loop {
            let events = self.hears().await;
            if done(&events) {
                return events;
            }
        }
    }

    async fn hears_nothing_else(&mut self) {
        let heard = self.hears_in(SOON * 6).await;
        assert!(heard.is_none(), "{heard:?}");
    }
}

async fn number(live: &Live, event: &str) -> u64 {
    let numbers = live.numbers(&[event.into()]).await;
    assert_eq!(numbers.len(), 1);
    numbers[0]
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < end, "never: {what}");
        sleep(Duration::from_millis(5)).await;
    }
}

fn is_working(live: &Live) -> bool {
    live.shared.as_ref().unwrap().0.state().task.is_some()
}

async fn passes_everything(db: Database) {
    starts_before_its_table_is_there(&db).await;
    copy(&db, QUICK).prepare().await.unwrap();
    reaches_the_other_copies(&db).await;
    tells_whoever_made_the_change(&db).await;
    is_the_same_in_every_copy(&db).await;
    loses_none(&db).await;
    gives_each_one_its_number(&db).await;
    asks_for_nothing_without_pages(&db).await;
    waits_for_the_database(&db).await;
    never_goes_back(&db).await;
    forgets_what_is_old(&db).await;
    keeps_any_name(&db).await;
}

/// The same as a database that is down for a while.
async fn starts_before_its_table_is_there(db: &Database) {
    let live = copy(db, QUICK);
    let mut page = Page::open(&live);
    live.announce("a");
    page.hears_nothing_else().await;
    live.prepare().await.unwrap();
    page.until(|events| events.contains_key("a")).await;
}

async fn reaches_the_other_copies(db: &Database) {
    let [one, two] = [copy(db, QUICK), copy(db, QUICK)];
    let mut pages = [Page::open(&one), Page::open(&one), Page::open(&two)];
    let before = pages[0].hears().await;
    for page in &mut pages[1..] {
        assert_eq!(page.hears().await, before);
    }
    one.announce("a");
    let mut heard = Vec::new();
    for page in &mut pages {
        heard.push(page.hears().await);
        page.hears_nothing_else().await;
    }
    assert!(heard[0]["a"] > before["a"]);
    assert_eq!((&heard[0], &heard[0]), (&heard[1], &heard[2]));

    // The ones of the same copy don't wait for it to look.
    let deaf = copy(db, DEAF);
    let mut page = Page::open(&deaf);
    page.hears().await;
    deaf.announce("a");
    assert!(page.hears().await["a"] > heard[0]["a"]);
}

async fn tells_whoever_made_the_change(db: &Database) {
    let [one, two] = [copy(db, QUICK), copy(db, QUICK)];
    let mut page = Page::open(&two);
    page.hears().await;
    let change = async || (Actions::new().event("items").announce("others"), "done");
    let routes = one.announcing(Router::new().route("/", post(change)));
    let request = Request::post("/").body(Body::empty()).unwrap();
    let answer = routes.oneshot(request).await.unwrap();
    let announced = answer.headers()["zingy-announced"].to_str().unwrap();
    let both = |events: &Events| events.contains_key("items") && events.contains_key("others");
    let heard = page.until(both).await;
    let expected = format!("items={} others={}", heard["items"], heard["others"]);
    assert_eq!(announced, expected);
}

/// A page that goes from one to another, as when one is updated, reloads nothing for it.
async fn is_the_same_in_every_copy(db: &Database) {
    let one = copy(db, QUICK);
    let mut page = Page::open(&one);
    number(&one, "a").await;
    number(&one, "b").await;
    let last = number(&one, "b").await;
    let seen = page.until(|events| events["b"] == last).await;
    drop((page, one));
    let new = copy(db, QUICK);
    assert_eq!(Page::open(&new).hears().await, seen);

    // What happened while nobody listened there.
    let last = number(&copy(db, QUICK), "a").await;
    until("nobody listens", || !is_working(&new)).await;
    let now = Page::open(&new).hears().await;
    assert_eq!((now["a"], now["b"]), (last, seen["b"]));
}

/// Everyone announcing the same at once.
async fn loses_none(db: &Database) {
    let copies = [(); 4].map(|()| copy(db, QUICK));
    let mut pages = copies.each_ref().map(Page::open);
    let announcing = copies.iter().flat_map(|live| (0..50).map(move |_| live));
    let announcing: Vec<_> = announcing
        .map(|live| {
            let live = live.clone();
            tokio::spawn(async move { number(&live, "busy").await })
        })
        .collect();
    let mut numbers = BTreeSet::new();
    for announced in announcing {
        // Two with the same number, and the page of one of them wouldn't know of the other.
        assert!(numbers.insert(announced.await.unwrap()));
    }
    let last = *numbers.last().unwrap();
    for page in &mut pages {
        page.until(|events| events.get("busy") == Some(&last)).await;
        page.hears_nothing_else().await;
    }
}

/// Several in the same statement, as when there are many.
async fn gives_each_one_its_number(db: &Database) {
    let live = copy(db, DEAF);
    let mut page = Page::open(&live);
    page.hears().await;
    let shared = live.shared.as_ref().unwrap();
    let (first, one) = oneshot::channel();
    let (second, two) = oneshot::channel();
    for announcer in [Some(first), None, Some(second)] {
        shared.add("several", announcer);
    }
    shared.start();
    let (one, two) = (one.await.unwrap(), two.await.unwrap());
    assert_eq!(two, one + 2);
    assert_eq!(page.hears().await["several"], two);
}

async fn asks_for_nothing_without_pages(db: &Database) {
    let live = copy(db, QUICK);
    assert!(!is_working(&live));
    let page = Page::open(&live);
    assert!(is_working(&live));
    drop(page);
    until("it stops", || !is_working(&live)).await;

    // To announce, only what it takes.
    live.announce("alone");
    live.finish().await;
    assert_eq!(count(db, "zingy_live WHERE event = 'alone'").await, 1);
    until("it stops", || !is_working(&live)).await;
}

async fn waits_for_the_database(db: &Database) {
    let [away, back] = match db {
        #[cfg(feature = "sqlserver")]
        Database::SqlServer(_) => [
            "EXEC sp_rename 'zingy_live', 'away'",
            "EXEC sp_rename 'away', 'zingy_live'",
        ],
        #[allow(unreachable_patterns)] // With only SQL Server.
        _ => [
            "ALTER TABLE zingy_live RENAME TO away",
            "ALTER TABLE away RENAME TO zingy_live",
        ],
    };
    let [one, two] = [copy(db, QUICK), copy(db, QUICK)];
    let mut pages = [Page::open(&one), Page::open(&two)];
    let before = pages[0].hears().await;
    pages[1].hears().await;
    run(db, away).await;
    // Whoever made the change isn't kept waiting.
    let start = Instant::now();
    for _ in 0..20 {
        assert!(one.numbers(&["a".into(), "b".into()]).await.is_empty());
    }
    assert!(start.elapsed() < NUMBERS);
    for page in &mut pages {
        page.hears_nothing_else().await;
    }
    run(db, back).await;
    for page in &mut pages {
        let both = |events: &Events| {
            ["a", "b"]
                .iter()
                .all(|event| events[*event] > before[*event])
        };
        let heard = page.until(both).await;
        // All at once, and not one by one: each was announced once or twice.
        assert!(heard["a"] >= before["a"] && heard.len() == before.len());
        page.hears_nothing_else().await;
    }
}

/// The clock of the database was wrong, and someone has corrected it.
async fn never_goes_back(db: &Database) {
    let live = copy(db, QUICK);
    let mut page = Page::open(&live);
    page.hears().await;
    let future = 9_000_000_000_000_u64;
    let sql = format!("UPDATE zingy_live SET number = {future} WHERE event = 'a'");
    run(db, &sql).await;
    page.until(|events| events["a"] == future).await;
    assert_eq!(number(&live, "a").await, future + 1);
    assert_eq!(page.hears().await["a"], future + 1);
    run(db, "DELETE FROM zingy_live WHERE event = 'a'").await;
}

async fn forgets_what_is_old(db: &Database) {
    let live = copy(db, QUICK);
    let now = number(&live, "new").await;
    let day = 24 * 60 * 60 * 1000;
    for (event, days) in [("older", 31), ("old", 29)] {
        let number = now - days * day;
        let sql = format!("INSERT INTO zingy_live (event, number) VALUES ('{event}', {number})");
        run(db, &sql).await;
    }
    let events = Page::open(&live).hears().await;
    assert!(!events.contains_key("older") && events.contains_key("old"));
}

async fn keeps_any_name(db: &Database) {
    let live = copy(db, QUICK);
    let mut page = Page::open(&live);
    page.hears().await;
    let long = "🦤".repeat(200);
    let names = ["Case", "case", "áé'\"?@P1", &long];
    // The ones that can't be don't stop the others.
    for name in ["", "with space", "zero\0", &"a".repeat(201)] {
        live.announce(name);
    }
    for name in names {
        live.announce(name);
    }
    let all = |events: &Events| names.iter().all(|name| events.contains_key(*name));
    let heard = page.until(all).await;
    assert!(!heard.keys().any(|name| name.contains([' ', '\0'])));
}

/// One saved before another, but that can be seen after it.
#[cfg(any(feature = "postgres", feature = "mysql"))]
macro_rules! sees_what_is_saved_late {
    ($db:expr, $pool:expr) => {
        let live = copy(&$db, QUICK);
        let first = number(&live, "late").await;
        let mut page = Page::open(&live);
        page.hears().await;
        let mut late = $pool.begin().await.unwrap();
        let sql = "UPDATE zingy_live SET number = number + 1 WHERE event = 'late'";
        sqlx::query(sql).execute(&mut *late).await.unwrap();
        let after = number(&copy(&$db, QUICK), "after").await;
        assert!(after > first + 1);
        let heard = page
            .until(|events| events.get("after") == Some(&after))
            .await;
        assert_eq!(heard["late"], first);
        page.hears_nothing_else().await;
        late.commit().await.unwrap();
        assert_eq!(page.hears().await["late"], first + 1);
    };
}

#[cfg(feature = "postgres")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn postgres() {
    test_database::postgres("live", async |db| {
        passes_everything(db.clone()).await;
        #[allow(irrefutable_let_patterns)] // With only PostgreSQL.
        let Database::Postgres(pool) = &db else {
            unreachable!()
        };
        sees_what_is_saved_late!(db, pool);
    })
    .await;
}

#[cfg(feature = "mysql")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MySQL"]
async fn mysql() {
    test_database::mysql("live", async |db| {
        passes_everything(db.clone()).await;
        #[allow(irrefutable_let_patterns)] // With only MySQL.
        let Database::MySql(pool) = &db else {
            unreachable!()
        };
        sees_what_is_saved_late!(db, pool);
    })
    .await;
}

#[cfg(feature = "sqlserver")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs SQL Server"]
async fn sql_server() {
    test_database::sql_server("live", async |db| {
        passes_everything(db.clone()).await;
        // As Azure has it, and many others.
        let sql = "ALTER DATABASE CURRENT SET READ_COMMITTED_SNAPSHOT ON WITH ROLLBACK IMMEDIATE";
        run(&db, sql).await;
        loses_none(&db).await;
    })
    .await;
}
