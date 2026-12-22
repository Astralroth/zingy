use axum::{Router, http::header, routing::get};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::LazyLock,
    time::SystemTime,
};

const HTMX: &str = include_str!("../assets/htmx.min.js");
const JS: &str = include_str!("../assets/zingy.js");
const THEME: &str = include_str!("../assets/theme.js");
const RELOAD: &str = include_str!("../assets/reload.js");
const CSS: &str = include_str!("../assets/zingy.css");

/// Changes whenever an asset does, so the browser never uses a stale one.
pub static VERSION: LazyLock<String> = LazyLock::new(|| {
    let mut hasher = DefaultHasher::new();
    (HTMX, JS, THEME, RELOAD, CSS).hash(&mut hasher);
    format!("{:x}", hasher.finish())
});

/// With `cargo dev`, when the application started, so that the pages know if it is
/// another one. `None` the rest of the time.
pub static STARTED: LazyLock<Option<String>> = LazyLock::new(|| {
    std::env::var_os("ZINGY_RELOAD")?;
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    Some(now.unwrap_or_default().as_nanos().to_string())
});

pub const STARTED_PATH: &str = "/_zingy/started";

pub fn routes() -> Router {
    let js = "text/javascript; charset=utf-8";
    let mut routes = Router::new();
    if let Some(started) = &*STARTED {
        let no_store = [(header::CACHE_CONTROL, "no-store")];
        routes = routes
            .route(
                STARTED_PATH,
                get(async move || (no_store, started.as_str())),
            )
            .route("/_zingy/reload.js", get(async move || asset(js, RELOAD)));
    }
    routes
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
