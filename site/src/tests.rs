use super::*;
use axum::routing::post;
use std::collections::{BTreeSet, VecDeque};
use zingy::testing::TestApp;

/// The examples may go to pages that only a real application has.
fn without_examples(html: &str) -> String {
    let mut pieces = html.split("<div class=\"example\">");
    let mut out = pieces.next().unwrap_or_default().to_string();
    for piece in pieces {
        // The code of the example, or what follows it.
        let end = piece
            .find("<figure class=\"code-block source\"")
            .unwrap_or(0);
        out.push_str(&piece[end..]);
    }
    out
}

/// Follows every link of the site, from the first page.
#[tokio::test]
async fn no_link_is_broken() {
    let app = TestApp::new(routes());
    let mut seen = BTreeSet::from(["/".to_string()]);
    let mut pending = VecDeque::from(["/".to_string()]);
    while let Some(url) = pending.pop_front() {
        let page = app.get(&url).await;
        page.assert_status(200).assert_no_html("style=\"");
        // The first page shows examples without a frame of their own.
        if url == "/" {
            for expected in ["/docs/start", "/components", "/api"] {
                page.assert_html(&format!("href=\"{expected}\""));
            }
        }
        for link in without_examples(page.body()).split("href=\"/").skip(1) {
            let link = link.split(['"', '#', '?']).next().unwrap();
            let link = format!("/{link}");
            let example = url == "/" && link.starts_with("/meetings");
            if !link.starts_with("/_zingy")
                && link != "/site.css"
                && !example
                && seen.insert(link.clone())
            {
                pending.push_back(link);
            }
        }
    }
    // What is exported is what can be reached.
    let exported = BTreeSet::from_iter(export::pages());
    let missing: Vec<_> = seen.difference(&exported).collect();
    assert!(missing.is_empty(), "{missing:?}");
    let components = catalog::all().count();
    assert!(
        seen.len() > components + api::ENTRIES.len(),
        "{}",
        seen.len()
    );
}

/// Without an email nothing is added. With one, a message says so.
#[tokio::test]
async fn adds_a_contact() {
    let routes = Router::new().route("/contacts", post(snippets::add_contact));
    let app = TestApp::new(routes);

    let wrong = app.post("/contacts").form([("name", "Ana")]).hx().await;
    wrong.assert_status(422).assert_text("Enter a valid email");

    let sent = [("name", "Ana"), ("email", "ana@example.com")];
    let added = app.post("/contacts").form(sent).hx().await;
    let message = "Ana was added, with ana@example.com.";
    added
        .assert_status(200)
        .assert_toast(Tone::Success, message);
}

#[tokio::test]
async fn finds_by_name() {
    let app = TestApp::new(routes());
    let find = async |q: &str| app.get("/find").form([("q", q)]).hx().await;
    let found = find("key figures").await;
    found.assert_html("/components/key-figures");
    let found = find("live").await;
    found.assert_html("/docs/live").assert_html("/api/live");
    find("").await.assert_no_html("/docs");
}

#[tokio::test]
async fn answers_the_examples() {
    let app = TestApp::new(routes());
    let added = app.post("/tasks").form([("text", "<b>")]).hx().await;
    added.assert_status(200).assert_text("<b>");
    for request in [
        app.post("/tasks").form([("text", " ")]),
        app.put("/items/7/name").form([("name", "")]),
        app.post("/messages").form([("name", "Ana"), ("text", "")]),
    ] {
        request.hx().await.assert_status(422);
    }
    for url in [
        "/notices",
        "/items/7",
        "/orders/7",
        "/calendar?month=2027-01",
        "/pages?page=99",
        "/numbers?from=99",
        "/customers/options?q=an",
        "/pictures/lamp.svg",
        "/votes",
    ] {
        app.get(url).hx().await.assert_status(200);
    }
    let wrong = app.get("/calendar?month=2027-13").hx().await;
    wrong.assert_status(404);
    // What is replaced comes back, so that it can be replaced again.
    for (url, id) in [
        ("/pages?page=2", "pages"),
        ("/calendar?month=2027-01", "calendar"),
    ] {
        let answer = app.get(url).hx().await;
        answer.assert_html(&format!("id=\"{id}\""));
    }
    // What isn't there: a page for people, and a message for the examples.
    let page = app.get("/invoices").await;
    page.assert_status(404).assert_text("There is nothing here");
}

#[tokio::test]
async fn is_exported_as_files() {
    let folder = std::env::temp_dir().join(format!("zingy-site-{}", std::process::id()));
    export::export(&folder, "zingy").await.unwrap();
    let read = |file: &str| std::fs::read_to_string(folder.join(file)).unwrap();
    let page = read("components/button.html");
    assert!(page.contains("href=\"/zingy/docs\"") && page.contains("src=\"/zingy/static.js\""));
    assert!(!page.contains("=\"/components"));
    assert!(read("404.html").contains("There is nothing here"));
    assert_eq!(read("docs.html"), read("docs/index.html"));
    let answers: serde_json::Value = serde_json::from_str(&read("answers.json")).unwrap();
    let tasks = &answers["POST /tasks"];
    assert_eq!(tasks[0]["status"], 422);
    let added = tasks[1]["body"].as_str().unwrap();
    assert!(added.contains("{{text}}") && added.contains("=\"/zingy/tasks/4\""));
    // Each address was really answered, and not by the message for the ones that aren't there.
    for (key, list) in answers.as_object().unwrap() {
        for answer in list.as_array().unwrap() {
            assert_eq!(
                answer["headers"]["hx-reswap"].is_string(),
                key == "GET /nothing",
                "{key}"
            );
        }
    }
    std::fs::remove_dir_all(folder).unwrap();
}
