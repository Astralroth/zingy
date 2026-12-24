use super::*;
use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use std::collections::{BTreeSet, VecDeque};
use tower::ServiceExt;

async fn send(method: &str, url: &str, htmx: bool, body: &str) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(url)
        .header("content-type", "application/x-www-form-urlencoded");
    if htmx {
        request = request.header("hx-request", "true");
    }
    let request = request.body(Body::from(body.to_owned())).unwrap();
    let answer = zingy::mount(routes()).oneshot(request).await.unwrap();
    let status = answer.status();
    let body = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8_lossy(&body).into_owned())
}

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
    let mut seen = BTreeSet::from(["/".to_string()]);
    let mut pending = VecDeque::from(["/".to_string()]);
    while let Some(url) = pending.pop_front() {
        let (status, html) = send("GET", &url, false, "").await;
        assert_eq!(status, StatusCode::OK, "{url}");
        assert!(!html.contains("style=\""), "{url}");
        // The first page shows examples without a frame of their own.
        if url == "/" {
            for expected in ["/docs/start", "/components", "/api"] {
                assert!(html.contains(&format!("href=\"{expected}\"")));
            }
        }
        for link in without_examples(&html).split("href=\"/").skip(1) {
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

#[tokio::test]
async fn finds_by_name() {
    let (_, html) = send("GET", "/find?q=key+figures", true, "").await;
    assert!(html.contains("/components/key-figures"), "{html}");
    let (_, html) = send("GET", "/find?q=live", true, "").await;
    assert!(html.contains("/docs/live") && html.contains("/api/live"));
    assert!(!send("GET", "/find?q=", true, "").await.1.contains("/docs"));
}

#[tokio::test]
async fn answers_the_examples() {
    let (status, html) = send("POST", "/tasks", true, "text=%3Cb%3E").await;
    assert!(status == StatusCode::OK && html.contains("&lt;b&gt;"));
    for (method, url, body) in [
        ("POST", "/tasks", "text=+"),
        ("PUT", "/items/7/name", "name="),
        ("POST", "/messages", "name=Ana&text="),
    ] {
        let (status, _) = send(method, url, true, body).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{url}");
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
        assert_eq!(send("GET", url, true, "").await.0, StatusCode::OK, "{url}");
    }
    assert_eq!(
        send("GET", "/calendar?month=2027-13", true, "").await.0,
        StatusCode::NOT_FOUND
    );
    // What is replaced comes back, so that it can be replaced again.
    for (url, id) in [
        ("/pages?page=2", "pages"),
        ("/calendar?month=2027-01", "calendar"),
    ] {
        let (_, html) = send("GET", url, true, "").await;
        assert!(html.contains(&format!("id=\"{id}\"")), "{url}");
    }
    // What isn't there: a page for people, and a message for the examples.
    let (status, html) = send("GET", "/invoices", false, "").await;
    assert!(status == StatusCode::NOT_FOUND && html.contains("There is nothing here"));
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
