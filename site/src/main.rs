//! The site of Zingy: what it is, its guide, its components and its API.
//!
//! `cargo run -p site`, and open http://localhost:3001 (change the port with `PORT`).

mod answers;
mod api;
mod catalog;
mod code;
mod examples;
mod guide;
mod landing;
mod page;
mod snippets;

use axum::{Router, extract::Path, extract::Query, http::header, routing::get};
use std::collections::HashMap;
use zingy::prelude::*;

fn routes() -> Router {
    let css = || async {
        let headers = [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ];
        (headers, include_str!("../assets/site.css"))
    };
    let guide = guide::CHAPTERS
        .iter()
        .fold(Router::new(), |routes, chapter| {
            routes.route(chapter.url, get(async || guide::show(chapter)))
        });
    guide
        .route("/", get(async || landing::landing()))
        .route("/components", get(async || page::components()))
        .route("/components/{name}", get(component))
        .route("/components/group/{name}", get(group))
        .route("/api", get(async || page::api_index()))
        .route("/api/{name}", get(entry))
        .route("/find", get(find))
        .route("/site.css", get(css))
        .merge(answers::routes())
        .fallback(answers::other)
}

async fn component(Path(name): Path<String>) -> Result<Html, WebError> {
    let found = catalog::all().find(|(_, c)| c.slug == name);
    let (group, component) = found.ok_or(WebError::NotFound)?;
    Ok(page::component(group, component))
}

async fn group(Path(name): Path<String>) -> Result<Html, WebError> {
    let found = catalog::GROUPS.iter().find(|group| group.slug == name);
    Ok(page::group(found.ok_or(WebError::NotFound)?))
}

async fn entry(Path(name): Path<String>) -> Result<Html, WebError> {
    let found = api::ENTRIES
        .iter()
        .find(|entry| api::slug(&entry.name) == name);
    Ok(page::api_entry(found.ok_or(WebError::NotFound)?))
}

/// The search of Ctrl+K: chapters, components and the rest of the API.
async fn find(Query(sent): Query<HashMap<String, String>>) -> Html {
    let q = sent.get("q").map_or("", |q| q.trim()).to_lowercase();
    if q.is_empty() {
        return Options::new().to_html();
    }
    let chapters = guide::CHAPTERS
        .iter()
        .map(|c| (c.title.to_string(), c.url.to_string()));
    let components = catalog::all().map(|(_, c)| (c.name.to_string(), c.url()));
    let others = api::ENTRIES
        .iter()
        .filter(|entry| catalog::all().all(|(_, c)| c.name != entry.name))
        .map(|entry| {
            let name = format!("{}{} in the API", entry.path, entry.name);
            (name, format!("/api/{}", api::slug(&entry.name)))
        });
    // "key figures" also finds `KeyFigures`.
    let joined = q.replace(' ', "");
    let mut found: Vec<_> = chapters
        .chain(components)
        .chain(others)
        .filter(|(name, _)| {
            let name = name.to_lowercase();
            name.contains(&q) || name.contains(&joined)
        })
        .collect();
    found.sort_by_key(|(name, _)| !name.to_lowercase().starts_with(&joined));
    let options = found.into_iter().take(10);
    options
        .fold(Options::new(), |all, (name, url)| all.option(url, name))
        .to_html()
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt().with_target(false).init();
    let host = std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".into());
    let port = std::env::var("PORT").unwrap_or_else(|_| "3001".into());
    zingy::serve(routes(), &format!("{host}:{port}")).await
}

#[cfg(test)]
mod tests;
