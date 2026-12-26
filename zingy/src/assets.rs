use axum::{
    Router,
    body::Bytes,
    extract::RawQuery,
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
    routing::{MethodRouter, get},
};
use flate2::{Compression, write::GzEncoder};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    sync::{Arc, LazyLock, OnceLock},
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
            .route("/_zingy/reload.js", asset(js, RELOAD));
    }
    routes
        .route("/_zingy/htmx.js", asset(js, HTMX))
        .route("/_zingy/zingy.js", asset(js, JS))
        .route("/_zingy/theme.js", asset(js, THEME))
        .route("/_zingy/zingy.css", asset("text/css; charset=utf-8", CSS))
}

/// It is compressed once, the first time that a browser accepts it, and kept.
fn asset(content_type: &'static str, content: &'static str) -> MethodRouter {
    let compressed = Arc::new(OnceLock::<Bytes>::new());
    get(
        async move |RawQuery(asked): RawQuery, headers: HeaderMap| -> Response {
            let asked = asked.as_deref().and_then(|query| query.strip_prefix("v="));
            let common = [
                (header::CONTENT_TYPE, content_type),
                (header::CACHE_CONTROL, cache(asked)),
                // Also without compressing it, or a cache would give that one to everybody.
                (header::VARY, "Accept-Encoding"),
            ];
            if !accepts_gzip(&headers) {
                return (common, content).into_response();
            }
            let body = compressed.get_or_init(|| gzip(content)).clone();
            (common, [(header::CONTENT_ENCODING, "gzip")], body).into_response()
        },
    )
}

/// While several copies of the application are updated one by one, the page of one can ask another
/// for its version. What it receives is not that one, so nobody can keep it with that address.
fn cache(asked: Option<&str>) -> &'static str {
    if asked.is_some_and(|version| version != VERSION.as_str()) {
        "no-store"
    } else {
        "public, max-age=31536000, immutable"
    }
}

fn gzip(content: &str) -> Bytes {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    let done = encoder.write_all(content.as_bytes());
    let bytes = done.and_then(|()| encoder.finish());
    bytes.expect("writing in memory doesn't fail").into()
}

/// Whether `Accept-Encoding` has gzip, and doesn't prefer the content as it is.
fn accepts_gzip(headers: &HeaderMap) -> bool {
    let (mut gzip, mut any, mut identity) = (None, None, None);
    let values = headers.get_all(header::ACCEPT_ENCODING).iter();
    for item in values
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
    {
        let mut parts = item.split(';').map(str::trim);
        let name = parts.next().unwrap_or_default().to_ascii_lowercase();
        let weight = parts.find_map(|part| {
            let (name, value) = part.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("q")
                .then_some(value.trim())
        });
        // Whatever can't be read counts as a no: the content as it is always works.
        let weight = weight.map_or(1.0, |value| value.parse::<f32>().unwrap_or(0.0));
        match name.as_str() {
            "gzip" | "x-gzip" => gzip = Some(weight),
            "*" => any = Some(weight),
            "identity" => identity = Some(weight),
            _ => {}
        }
    }
    let gzip = gzip.or(any).unwrap_or(0.0);
    gzip > 0.0 && gzip >= identity.unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::{Method, Request},
    };
    use flate2::read::GzDecoder;
    use std::io::Read;
    use tower::ServiceExt;

    const ALL: [(&str, &str); 4] = [
        ("/_zingy/htmx.js", HTMX),
        ("/_zingy/zingy.js", JS),
        ("/_zingy/theme.js", THEME),
        ("/_zingy/zingy.css", CSS),
    ];

    async fn ask(method: Method, url: &str, accepts: Option<&str>) -> (HeaderMap, Bytes) {
        let mut request = Request::builder().method(method).uri(url);
        if let Some(accepts) = accepts {
            request = request.header(header::ACCEPT_ENCODING, accepts);
        }
        let request = request.body(Body::empty()).unwrap();
        // With everything else that changes the headers.
        let routes = crate::mount(Router::new());
        let (parts, body) = routes.oneshot(request).await.unwrap().into_parts();
        assert_eq!(parts.status, 200, "{url}");
        (parts.headers, to_bytes(body, usize::MAX).await.unwrap())
    }

    #[tokio::test]
    async fn sends_them_compressed_to_whoever_accepts_it() {
        let mut total = 0;
        for (url, content) in ALL {
            let (plain, body) = ask(Method::GET, url, None).await;
            assert_eq!(body, content.as_bytes(), "{url}");
            assert!(!plain.contains_key(header::CONTENT_ENCODING));
            let (headers, body) = ask(Method::GET, url, Some("gzip, deflate, br, zstd")).await;
            assert_eq!(headers[header::CONTENT_ENCODING], "gzip");
            assert_eq!(headers[header::CONTENT_LENGTH], body.len().to_string());
            let mut text = String::new();
            GzDecoder::new(&body[..]).read_to_string(&mut text).unwrap();
            assert_eq!(text, content, "{url}");
            total += body.len();
            for headers in [&plain, &headers] {
                let vary: Vec<_> = headers.get_all(header::VARY).iter().collect();
                assert_eq!(vary, ["Accept-Encoding", "HX-Request"]);
            }
            // Only the headers, and the same ones.
            let (head, body) = ask(Method::HEAD, url, Some("gzip")).await;
            assert!(body.is_empty());
            assert_eq!(head, headers);
        }
        assert!(total < 70_000, "{total} bytes");
    }

    #[tokio::test]
    async fn another_version_is_not_kept() {
        let version = VERSION.as_str();
        for (url, content) in ALL {
            for (query, kept) in [
                (String::new(), true),
                (format!("?v={version}"), true),
                ("?v=another".into(), false),
            ] {
                let (headers, body) = ask(Method::GET, &format!("{url}{query}"), None).await;
                assert_eq!(body, content.as_bytes());
                let cache = headers[header::CACHE_CONTROL].to_str().unwrap();
                assert_eq!(cache.contains("immutable"), kept, "{url}{query}: {cache}");
                assert_eq!(cache == "no-store", !kept);
            }
        }
    }

    #[test]
    fn knows_who_accepts_it() {
        let accepts = |values: &[&'static str]| {
            let values = values
                .iter()
                .map(|v| (header::ACCEPT_ENCODING, v.parse().unwrap()));
            accepts_gzip(&values.collect())
        };
        for yes in [
            "gzip",
            "br, GZIP",
            "x-gzip",
            "gzip;q=0.5",
            "br;q=1.0, gzip; Q=0.001",
            "*",
            "*;q=0.1",
            "identity;q=0, gzip;q=0.2",
            "identity;q=0.5, *;q=0.5",
        ] {
            assert!(accepts(&[yes]), "{yes}");
        }
        for no in [
            "",
            "br",
            "identity",
            "gzip;q=0",
            "gzip;q=0.000, *",
            "*;q=0",
            "gzip;q=0.5, identity",
            "gzip;q=nonsense",
            "gzipped",
        ] {
            assert!(!accepts(&[no]), "{no}");
        }
        assert!(!accepts(&[]));
        // The same header, in two lines.
        assert!(accepts(&["br", "gzip"]));
    }
}
