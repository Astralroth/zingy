use super::*;
use crate::test_database::{self, count as rows, run};

const HOUR: Duration = Duration::from_secs(60 * 60);

/// A copy of the application.
fn copy(db: &Database, name: &str, max: u32, window: Duration) -> SharedAttempts {
    SharedAttempts::new(db.clone(), name, max, window)
}

async fn passes_everything(db: Database) {
    let first = copy(&db, "first", 1, HOUR);
    assert!(first.allow("a").await.is_err(), "it has no table yet");
    first.prepare().await.unwrap();
    first.prepare().await.unwrap();
    counts_the_ones_of_all(&db).await;
    lets_only_so_many(&db).await;
    keeps_no_key(&db).await;
    does_not_ask_again(&db).await;
    starts_again_after_its_time(&db).await;
    cleans_by_itself(&db).await;
    without_a_database_it_is_an_error(&db).await;
}

async fn counts_the_ones_of_all(db: &Database) {
    let copies = [(); 2].map(|()| copy(db, "all", 2, HOUR));
    let [one, two] = &copies;
    assert!(one.allow("a").await.unwrap() && two.allow("a").await.unwrap());
    assert!(!one.allow("a").await.unwrap() && !two.allow("a").await.unwrap());
    assert!(one.allow("b").await.unwrap());
    // The same key in another limit.
    assert!(copy(db, "other", 2, HOUR).allow("a").await.unwrap());
    one.clear("a").await.unwrap();
    assert!(one.allow("a").await.unwrap());
}

/// Everyone at once, with the same key and with others.
async fn lets_only_so_many(db: &Database) {
    let copies = [(); 3].map(|()| copy(db, "many", 7, HOUR));
    let trying: Vec<_> = (0..240)
        .map(|n| {
            let (limit, key) = (copies[n % 3].clone(), format!("key {}", n % 4));
            tokio::spawn(async move { (n % 4, limit.allow(&key).await.unwrap()) })
        })
        .collect();
    let mut allowed = [0; 4];
    for tried in trying {
        let (key, yes) = tried.await.unwrap();
        allowed[key] += u32::from(yes);
    }
    assert_eq!(allowed, [7; 4]);
}

async fn keeps_no_key(db: &Database) {
    run(db, "DELETE FROM zingy_attempts").await;
    let limit = copy(db, "private", 1, HOUR);
    limit.allow("ana@example.com").await.unwrap();
    assert_eq!(rows(db, "zingy_attempts").await, 1);
    let with_key = "zingy_attempts WHERE digest LIKE '%ana%'";
    assert_eq!(rows(db, with_key).await, 0);
}

/// Whoever insists gets a no from the memory, for a while and only in that copy.
async fn does_not_ask_again(db: &Database) {
    let [one, two] = [(); 2].map(|()| copy(db, "again", 1, HOUR));
    assert!(one.allow("a").await.unwrap() && !one.allow("a").await.unwrap());
    run(db, "DELETE FROM zingy_attempts").await;
    assert!(!one.allow("a").await.unwrap());
    assert!(two.allow("a").await.unwrap());
    one.clear("a").await.unwrap();
    assert!(one.allow("a").await.unwrap());
}

async fn starts_again_after_its_time(db: &Database) {
    let window = Duration::from_secs(2);
    let [one, two] = [(); 2].map(|()| copy(db, "short", 1, window));
    assert!(one.allow("a").await.unwrap() && !two.allow("a").await.unwrap());
    tokio::time::sleep(window + Duration::from_millis(50)).await;
    assert!(two.allow("a").await.unwrap());
}

async fn cleans_by_itself(db: &Database) {
    run(db, "DELETE FROM zingy_attempts").await;
    // Many, as after an attack. The last ones have not ended.
    for start in (0..2500).step_by(500) {
        let values: Vec<_> = (start..start + 500)
            .map(|n| format!("('{n}', 1, 1)"))
            .collect();
        let sql = "INSERT INTO zingy_attempts (digest, tried, ends_at) VALUES";
        run(db, &format!("{sql} {}", values.join(", "))).await;
    }
    run(
        db,
        "INSERT INTO zingy_attempts (digest, tried, ends_at) VALUES ('later', 1, 9000000000000)",
    )
    .await;
    let limit = copy(db, "clean", 9, Duration::from_millis(700));
    limit.allow("a").await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    // This one ends after the first time that it cleans.
    limit.allow("b").await.unwrap();
    let end = Instant::now() + Duration::from_secs(30);
    while rows(db, "zingy_attempts").await > 1 {
        assert!(Instant::now() < end, "they are still there");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // And then it rests, until there are more.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(limit.cleaning.load(SeqCst), IDLE);
    run(db, "DELETE FROM zingy_attempts").await;
}

async fn without_a_database_it_is_an_error(db: &Database) {
    let limit = copy(db, "away", 5, HOUR);
    run(db, "DROP TABLE zingy_attempts").await;
    for _ in 0..3 {
        assert!(limit.allow("a").await.is_err());
        assert!(limit.clear("a").await.is_err());
    }
}

#[cfg(feature = "postgres")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs PostgreSQL"]
async fn postgres() {
    test_database::postgres("attempts", passes_everything).await;
}

#[cfg(feature = "mysql")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs MySQL"]
async fn mysql() {
    test_database::mysql("attempts", passes_everything).await;
}

#[cfg(feature = "sqlserver")]
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs SQL Server"]
async fn sql_server() {
    test_database::sql_server("attempts", passes_everything).await;
}
