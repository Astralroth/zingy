use crate::data::{Customers, Settings};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, request::Builder},
};
use tower::ServiceExt;

fn app(customers: Customers) -> Router {
    zingy::mount(crate::routes(customers))
}

fn form(method: &str, url: &str) -> Builder {
    Request::builder()
        .method(method)
        .uri(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("sec-fetch-site", "same-origin")
}

/// Returns the status, the `HX-Trigger` header and the body.
async fn send(app: &Router, request: Request<Body>) -> (StatusCode, String, String) {
    let r = app.clone().oneshot(request).await.unwrap();
    let trigger = r
        .headers()
        .get("hx-trigger")
        .map_or("", |v| v.to_str().unwrap())
        .to_owned();
    let status = r.status();
    let body = to_bytes(r.into_body(), usize::MAX).await.unwrap();
    (status, trigger, String::from_utf8(body.into()).unwrap())
}

async fn view(app: &Router, url: &str) -> (StatusCode, String) {
    let (status, _, body) = send(app, Request::get(url).body(Body::empty()).unwrap()).await;
    (status, body)
}

async fn whole_page_or_fragment(app: &Router) {
    assert!(
        view(app, "/customers")
            .await
            .1
            .starts_with("<!DOCTYPE html>")
    );
    let htmx = || Request::get("/customers").header("hx-request", "true");
    let (_, _, fragment) = send(app, htmx().body(Body::empty()).unwrap()).await;
    assert!(fragment.starts_with("<div id=\"list\""));
    let back = htmx().header("hx-history-restore-request", "true");
    let (_, _, page) = send(app, back.body(Body::empty()).unwrap()).await;
    assert!(page.starts_with("<!DOCTYPE html>"));
}

async fn searches_and_paginates(app: &Router) {
    let (_, html) = view(app, "/customers?q=N%C3%9A%C3%91EZ").await;
    assert!(html.contains("Camila Núñez") && !html.contains("Ana Rojas"));
    // The search text is kept, properly encoded.
    let (_, html) = view(app, "/customers?q=a%26b%20").await;
    assert!(html.contains("q=a%26b+&amp;page=1") && html.contains("No customers match"));
    // A page out of range becomes the last one.
    let (_, html) = view(app, "/customers?page=99").await;
    assert!(html.contains("3 / 3") && !html.contains("Next"));
}

async fn creates_edits_and_deletes(app: &Router) {
    let (status, trigger, _) = send(
        app,
        form("POST", "/customers")
            .body("name=Zo%C3%A9+%3Cb%3E&email=zoe%40example.com&active=true".into())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(trigger.contains("customers-changed") && trigger.contains("Zo\\u00e9"));
    let (_, html) = view(app, "/customers?q=zoe").await;
    assert!(html.contains("Zoé &lt;b&gt;") && !html.contains("Zoé <b>"));

    let change = form("PUT", "/customers/21").body("name=Zulema&email=z%40example.com".into());
    assert_eq!(send(app, change.unwrap()).await.0, StatusCode::OK);
    let (_, html) = view(app, "/customers?q=zulema").await;
    assert!(html.contains("Inactive"));

    let delete = || form("DELETE", "/customers/21").body(Body::empty()).unwrap();
    assert_eq!(send(app, delete()).await.0, StatusCode::OK);
    assert_eq!(send(app, delete()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(view(app, "/customers/21").await.0, StatusCode::NOT_FOUND);
}

async fn returns_form_errors(app: &Router) {
    let request = form("POST", "/customers")
        .body("name=+&email=bad".into())
        .unwrap();
    let (status, trigger, html) = send(app, request).await;
    assert_eq!(
        (status, trigger.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "")
    );
    assert!(html.contains("Enter a name.") && html.contains("value=\"bad\""));
}

async fn rejects_cross_site_requests(app: &Router) {
    let cases = [
        (Some("cross-site"), None, StatusCode::FORBIDDEN),
        (Some("same-site"), None, StatusCode::FORBIDDEN),
        (None, Some("https://evil.example"), StatusCode::FORBIDDEN),
        (None, Some("null"), StatusCode::FORBIDDEN),
        (None, Some("http://localhost:3000"), StatusCode::OK),
    ];
    for (n, (site, origin, expected)) in cases.into_iter().enumerate() {
        let mut r =
            Request::delete(format!("/customers/{}", n + 1)).header("host", "localhost:3000");
        if let Some(site) = site {
            r = r.header("sec-fetch-site", site);
        }
        if let Some(origin) = origin {
            r = r.header("origin", origin);
        }
        assert_eq!(
            send(app, r.body(Body::empty()).unwrap()).await.0,
            expected,
            "case {n}"
        );
    }
}

async fn serves_assets_and_components(app: &Router) {
    for url in [
        "/_zingy/htmx.js",
        "/_zingy/zingy.js",
        "/_zingy/zingy.css",
        "/components",
    ] {
        let r = app
            .clone()
            .oneshot(Request::get(url).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), StatusCode::OK, "{url}");
        assert!(r.headers().contains_key("content-security-policy"));
    }
}

async fn treats_special_characters_as_text(app: &Router) {
    for text in [
        "%25",
        "_",
        "%5BA%5D",
        "%5C",
        "%27%3B+DROP+TABLE+customers%3B--",
    ] {
        let (status, html) = view(app, &format!("/customers?q={text}")).await;
        assert!(
            status == StatusCode::OK && html.contains("No customers match"),
            "{text}"
        );
    }
    // The longest name allowed, with characters that take two units each.
    let body = format!(
        "name={}&email=long%40example.com",
        "%F0%9F%8E%89".repeat(80)
    );
    let request = form("POST", "/customers").body(body.into()).unwrap();
    assert_eq!(send(app, request).await.0, StatusCode::OK);
    assert!(
        view(app, "/customers?q=long%40")
            .await
            .1
            .contains(&"🎉".repeat(80))
    );
}

/// Runs each check as its own test, with the data in memory.
macro_rules! in_memory {
    ($($check:ident),* $(,)?) => {
        mod in_memory {
            $(#[tokio::test]
            async fn $check() {
                super::$check(&super::app(super::Customers::in_memory())).await;
            })*
        }
    };
}

in_memory!(
    whole_page_or_fragment,
    searches_and_paginates,
    creates_edits_and_deletes,
    returns_form_errors,
    rejects_cross_site_requests,
    serves_assets_and_components,
    treats_special_characters_as_text,
);

/// The same checks against SQL Server (LocalDB, or `TEST_DB_HOST`), in a database that is deleted afterwards.
#[tokio::test]
#[ignore = "needs SQL Server"]
async fn sql_server() {
    let settings = Settings {
        host: std::env::var("TEST_DB_HOST").unwrap_or_else(|_| r"(localdb)\MSSQLLocalDB".into()),
        port: None,
        database: format!("zingy_test_{}", std::process::id()),
        login: None,
        trust_cert: false,
    };
    let settings = std::sync::Arc::new(settings);
    let shared = settings.clone();
    // As a separate task, a failed check still lets the database be deleted.
    let checks = tokio::spawn(async move {
        let first = Customers::connect(&shared).await.unwrap();
        // Connecting again must not repeat the migrations.
        let customers = Customers::connect(&shared).await.unwrap();
        drop(first);
        let app = &app(customers);
        searches_and_paginates(app).await;
        creates_edits_and_deletes(app).await;
        returns_form_errors(app).await;
        rejects_cross_site_requests(app).await;
        treats_special_characters_as_text(app).await;
    });
    let result = checks.await;
    Customers::drop_test_database(&settings).await.unwrap();
    result.unwrap();
}
