use axum::{Router, http::header, routing::get};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::LazyLock,
};

const HTMX: &str = include_str!("../assets/htmx.min.js");
const JS: &str = include_str!("../assets/zingy.js");
const THEME: &str = include_str!("../assets/theme.js");
const CSS: &str = include_str!("../assets/zingy.css");

/// Changes whenever an asset does, so the browser never uses a stale one.
pub static VERSION: LazyLock<String> = LazyLock::new(|| {
    let mut hasher = DefaultHasher::new();
    (HTMX, JS, THEME, CSS).hash(&mut hasher);
    format!("{:x}", hasher.finish())
});

pub fn routes() -> Router {
    let js = "text/javascript; charset=utf-8";
    Router::new()
        .route("/_zingy/htmx.js", get(async move || asset(js, HTMX)))
        .route("/_zingy/zingy.js", get(async move || asset(js, JS)))
        .route("/_zingy/theme.js", get(async move || asset(js, THEME)))
        .route(
            "/_zingy/zingy.css",
            get(async || asset("text/css; charset=utf-8", CSS)),
        )
}

fn asset(
    content_type: &'static str,
    content: &'static str,
) -> ([(header::HeaderName, &'static str); 2], &'static str) {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        content,
    )
}
