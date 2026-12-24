//! The site as files, for places that only serve files, such as GitHub Pages.
//!
//! `cargo run -p site -- export target/site zingy`, where `zingy` is the folder it will be in.
//!
//! The examples go on working: what the server answers to them is saved in `answers.json`, and
//! `assets/static.js` gives it back.

use crate::{api, catalog, guide, options, routes};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io, path::Path};
use tower::ServiceExt;
use zingy::prelude::*;

const SCRIPT: &str = include_str!("../assets/static.js");

/// What is copied as it is.
const FILES: [&str; 8] = [
    "/_zingy/htmx.js",
    "/_zingy/theme.js",
    "/_zingy/zingy.css",
    "/_zingy/zingy.js",
    "/pictures/chair.svg",
    "/pictures/desk.svg",
    "/pictures/lamp.svg",
    "/site.css",
];

/// Every page.
pub fn pages() -> Vec<String> {
    let fixed = ["/", "/components", "/api"];
    // The only example whose addresses are also pages.
    let orders = ["/orders", "/orders/7", "/orders/8"];
    let entries = api::ENTRIES
        .iter()
        .map(|entry| format!("/api/{}", api::slug(&entry.name)));
    fixed
        .into_iter()
        .chain(orders)
        .chain(guide::CHAPTERS.iter().map(|chapter| chapter.url))
        .map(String::from)
        .chain(catalog::GROUPS.iter().map(|group| group.url()))
        .chain(catalog::all().map(|(_, component)| component.url()))
        .chain(entries)
        .collect()
}

struct Answer {
    status: StatusCode,
    /// The ones for htmx.
    headers: BTreeMap<String, String>,
    body: String,
}

async fn ask(app: &Router, method: &str, url: &str, body: &str, htmx: bool) -> Answer {
    let mut request = Request::builder()
        .method(method)
        .uri(url)
        .header("content-type", "application/x-www-form-urlencoded");
    if htmx {
        request = request.header("hx-request", "true");
    }
    let request = request.body(Body::from(body.to_owned()));
    let answer = app
        .clone()
        .oneshot(request.expect("the address is valid"))
        .await
        .expect("it always answers");
    let status = answer.status();
    let headers = answer
        .headers()
        .iter()
        .filter(|(name, _)| name.as_str().starts_with("hx-"))
        .filter_map(|(name, value)| Some((name.to_string(), value.to_str().ok()?.to_string())))
        .collect();
    let body = to_bytes(answer.into_body(), usize::MAX).await;
    let body = String::from_utf8(body.expect("it is in memory").into()).expect("it is text");
    Answer {
        status,
        headers,
        body,
    }
}

/// What the server answers to each example: for each address, a list whose first answer with the
/// same `when` is the good one. `{{text}}` is what was sent as `text`.
async fn answers(app: &Router) -> Value {
    let mut all: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    let mut add = async |method: &str, path: &str, when: &[(&str, &str)], sent: &str| {
        let url = match method {
            "GET" if !sent.is_empty() => format!("{path}?{sent}"),
            _ => path.to_string(),
        };
        let answer = ask(app, method, &url, sent, true).await;
        let when: BTreeMap<_, _> = when.iter().copied().collect();
        all.entry(format!("{method} {path}"))
            .or_default()
            .push(json!({
                "when": when,
                "status": answer.status.as_u16(),
                "headers": answer.headers,
                "body": answer.body,
            }));
    };
    const TEXT: &str = "text=%7B%7Btext%7D%7D";
    const NAME: &str = "name=%7B%7Bname%7D%7D";

    add("GET", "/stock/lamp", &[], "").await;
    add("GET", "/notices", &[], "").await;
    add("GET", "/reports/sales", &[], "").await;
    for path in ["/orders", "/orders/7", "/orders/8"] {
        add("GET", path, &[], "").await;
    }
    add("GET", "/items/7", &[("side", "true")], "side=true").await;
    add("GET", "/items/7", &[], "").await;
    add("PUT", "/items/7/name", &[("name", "")], "name=").await;
    add("PUT", "/items/7/name", &[], NAME).await;
    add("POST", "/tasks", &[("text", "")], "text=").await;
    add("POST", "/tasks", &[], TEXT).await;
    for id in 1..=4 {
        for method in ["PUT", "DELETE"] {
            add(method, &format!("/tasks/{id}"), &[], "").await;
        }
    }
    let empty = format!("{NAME}&text=");
    add("POST", "/messages", &[("text", "")], &empty).await;
    add("POST", "/messages", &[], &format!("{NAME}&{TEXT}")).await;
    for path in ["/votes/useful", "/votes/like"] {
        for vote in ["yes", "no", ""] {
            add("POST", path, &[("vote", vote)], &format!("vote={vote}")).await;
        }
    }
    for page in 1..=12 {
        let page = page.to_string();
        add("GET", "/pages", &[("page", &page)], &format!("page={page}")).await;
    }
    for from in ["3", "6", "9"] {
        add(
            "GET",
            "/numbers",
            &[("from", from)],
            &format!("from={from}"),
        )
        .await;
    }
    // One year before and after the one of the example.
    for year in 2025..=2027 {
        for month in 1..=12 {
            let month = format!("{year}-{month:02}");
            let sent = format!("month={month}");
            add("GET", "/calendar", &[("month", &month)], &sent).await;
        }
    }
    add("GET", "/customers/options", &[], "").await;
    add("GET", "/find", &[("q", "")], "q=").await;
    // What the examples ask for and nobody answers.
    add("GET", "/nothing", &[], "").await;

    // These are filtered in the browser.
    let none = Options::new().to_html().into_string();
    let every = options()
        .fold(Options::new(), |all, (name, url)| all.option(url, name))
        .to_html()
        .into_string();
    let find = all.entry("GET /find".into()).or_default();
    find.push(json!({ "when": {}, "status": 200, "headers": {}, "body": every, "none": none }));
    for customers in all.entry("GET /customers/options".into()).or_default() {
        customers["none"] = json!(none);
    }
    json!(all)
}

/// Every address that starts at the root goes inside `base`. A quote in a text is `&quot;`, so
/// this only finds attributes.
fn move_to(html: &str, base: &str) -> String {
    html.replace("=\"/", &format!("=\"{base}/"))
}

fn save(folder: &Path, url: &str, content: &str) -> io::Result<()> {
    let file = folder.join(url.trim_start_matches('/'));
    fs::create_dir_all(file.parent().unwrap_or(folder))?;
    fs::write(file, content)
}

/// Writes the site in `folder`. `base` is the folder of the address it will be in, or nothing.
pub async fn export(folder: &Path, base: &str) -> io::Result<usize> {
    // Without its first bar: some terminals of Windows would take it for a folder of the disk.
    let base = match base.trim_matches('/') {
        "" => String::new(),
        base => format!("/{base}"),
    };
    let base = base.as_str();
    let app = zingy::mount(routes());
    let page = |html: &str| {
        let script = "<script src=\"/static.js\" defer></script></head>";
        move_to(&html.replacen("</head>", script, 1), base)
    };
    let pages = pages();
    for url in &pages {
        let answer = ask(&app, "GET", url, "", false).await;
        if answer.status != StatusCode::OK {
            return Err(io::Error::other(format!("{url}: {}", answer.status)));
        }
        let html = page(&answer.body);
        if url == "/" {
            save(folder, "index.html", &html)?;
            continue;
        }
        save(folder, &format!("{url}.html"), &html)?;
        // There is a folder with the same name, and some servers would look inside it.
        let inside = format!("{url}/");
        if pages.iter().any(|other| other.starts_with(&inside)) {
            save(folder, &format!("{url}/index.html"), &html)?;
        }
    }
    let missing = ask(&app, "GET", "/nothing", "", false).await;
    save(folder, "404.html", &page(&missing.body))?;
    for url in FILES {
        save(folder, url, &ask(&app, "GET", url, "", false).await.body)?;
    }
    let mut answers = answers(&app).await;
    for answer in answers
        .as_object_mut()
        .into_iter()
        .flat_map(|all| all.values_mut())
        .flat_map(|list| list.as_array_mut().into_iter().flatten())
    {
        if let Some(html) = answer["body"].as_str() {
            answer["body"] = json!(move_to(html, base));
        }
    }
    save(folder, "answers.json", &answers.to_string())?;
    save(folder, "static.js", SCRIPT)?;
    Ok(pages.len())
}
