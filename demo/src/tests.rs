use crate::{
    account::SESSION,
    data::{
        CustomerOrder, Database, Emails, Engine, MAX_ATTACHMENTS, NewAttachment, NewRequest,
        Priority, Role, Settings, User, UserSaved, WorkRequest,
    },
    outbox::Outbox,
};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, request::Builder},
    response::Response,
};
use futures_util::StreamExt;
use std::time::Duration;
use tower::ServiceExt;
use zingy::auth::{SessionToken, hash_password};
use zingy::mail::{MailSettings, Security};
use zingy::{Email, Jobs, Mailer, WebError};

const EMAIL: &str = "test@example.com";
const PASSWORD: &str = "only for tests";
const SETUP: &str = "setup-token";

/// The application and the cookie of someone who has signed in.
struct App {
    db: Database,
    router: Router,
    cookie: String,
}

async fn app(db: Database) -> App {
    prepare(&db).await;
    let hash = hash_password(PASSWORD.into()).await.unwrap();
    db.create_first_user("Test", EMAIL, &hash).await.unwrap();
    let cookie = session(&db, SESSION).await;
    App {
        router: router(&db),
        db,
        cookie,
    }
}

/// Like `main`, before the first copy of the application starts.
async fn prepare(db: &Database) {
    let state = crate::AppState::new(db.clone(), "https://zingy.test/");
    state.prepare().await.unwrap();
}

/// Each one is another copy of the application.
fn router(db: &Database) -> Router {
    let state = crate::AppState::new(db.clone(), "https://zingy.test/");
    zingy::mount(crate::routes(state))
}

/// Starts a session and returns its cookie.
async fn session(db: &Database, duration: Duration) -> String {
    let (user, _) = db.find_login(EMAIL).await.unwrap().unwrap();
    let token = SessionToken::new().unwrap();
    db.create_session(&token.digest(), user.id, duration)
        .await
        .unwrap();
    cookie_pair(token.cookie(duration).to_str().unwrap())
}

/// What the browser sends back after receiving a `Set-Cookie`.
fn cookie_pair(set_cookie: &str) -> String {
    set_cookie.split(';').next().unwrap().into()
}

fn form(method: &str, url: &str) -> Builder {
    Request::builder()
        .method(method)
        .uri(url)
        .header("content-type", "application/x-www-form-urlencoded")
        .header("sec-fetch-site", "same-origin")
}

/// Sends a request as someone who has signed in. Returns the status, the
/// `HX-Trigger` header and the body.
async fn send(app: &App, mut request: Request<Body>) -> (StatusCode, String, String) {
    request
        .headers_mut()
        .insert("cookie", app.cookie.parse().unwrap());
    let r = call(&app.router, request).await;
    let trigger = header(&r, "hx-trigger");
    (r.status(), trigger, text(r).await)
}

/// Sends a request as it is.
async fn call(router: &Router, request: Request<Body>) -> Response {
    router.clone().oneshot(request).await.unwrap()
}

fn header(response: &Response, name: &str) -> String {
    response
        .headers()
        .get(name)
        .map_or("", |v| v.to_str().unwrap())
        .to_owned()
}

async fn text(response: Response) -> String {
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(body.into()).unwrap()
}

async fn view(app: &App, url: &str) -> (StatusCode, String) {
    let (status, _, body) = send(app, Request::get(url).body(Body::empty()).unwrap()).await;
    (status, body)
}

async fn whole_page_or_fragment(app: &App) {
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

async fn searches_and_paginates(app: &App) {
    let (_, html) = view(app, "/customers?q=N%C3%9A%C3%91EZ").await;
    assert!(html.contains("Camila Núñez") && !html.contains("Ana Rojas"));
    // The search text is kept, properly encoded.
    let (_, html) = view(app, "/customers?q=a%26b%20").await;
    assert!(
        html.contains("q=a%26b+&amp;sort=name&amp;page=1") && html.contains("No customers match")
    );
    // A page out of range becomes the last one.
    let (_, html) = view(app, "/customers?page=99").await;
    assert!(html.contains("3 / 3") && !html.contains("Next"));
}

async fn sorts_customers(app: &App) {
    let all = async |sort: &str| {
        let mut found = Vec::new();
        for page in 1.. {
            let url = format!("/customers?sort={sort}&page={page}");
            let (status, html) = view(app, &url).await;
            assert_eq!(status, StatusCode::OK);
            let body = html.split("<tbody>").nth(1).unwrap();
            let rows = body.split("<tr>").skip(1);
            found.extend(rows.map(|row| row.split("</td>").take(3).collect::<String>()));
            if !html.contains("Next") {
                return found;
            }
        }
        unreachable!()
    };
    let names = all("name").await;
    assert!(names.len() > 10);
    for column in ["name", "email", "status"] {
        let (up, mut down) = (all(column).await, all(&format!("-{column}")).await);
        down.reverse();
        assert_eq!(up, down, "{column}");
        let mut everyone = up;
        everyone.sort();
        let mut expected = names.clone();
        expected.sort();
        assert_eq!(everyone, expected, "{column}");
    }
    assert!(all("email").await != names);
    // Anything else is ignored: it never reaches the query.
    assert_eq!(all("id;DROP+TABLE+customers").await, names);
}

async fn changes_tabs_without_the_page(app: &App) {
    let get = async |url: &str| {
        let request = Request::get(url).header("cookie", &app.cookie);
        let request = request.header("hx-request", "true");
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    let html = get("/requests?view=pending&q=abc&sort=due").await;
    assert!(html.starts_with("<div id=\"list\"") && !html.contains("<html"));
    // What the search sends too, so that it stays in the same tab.
    assert!(html.contains("name=\"view\" value=\"pending\""));
    assert!(html.contains("aria-current=\"true\">Pending</a>"));
    // Every column can be hidden, except the first one.
    assert!(html.contains("popovertarget=\"columns-requests\""));
    assert!(html.contains("value=\"Assigned to\" checked") && !html.contains("value=\"Request\""));
    assert_eq!(html.matches("data-column=").count(), 5);
    // The other tabs keep the search and the order.
    let done = html.split("<a ").find(|a| a.contains(">Done</a>")).unwrap();
    assert!(done.contains("hx-get=\"/requests?q=abc&amp;view=done") && done.contains("sort=due"));

    let html = get("/requests/board?mine=true").await;
    assert!(html.starts_with("<div id=\"board\"") && !html.contains("<html"));
    assert!(html.contains("aria-current=\"true\">Assigned to me</a>"));
}

async fn offers_shortcuts_in_the_list(app: &App) {
    let (_, html) = view(app, "/requests").await;
    for (key, action, to) in [
        ("n", "click", "#new-request"),
        ("/", "focus", "#filters [name=q]"),
        ("b", "link", "/requests/board"),
        ("c", "link", "/requests/calendar"),
    ] {
        let item = format!("data-key=\"{key}\" data-action=\"{action}\" data-to=\"{to}\"");
        assert!(html.contains(&item), "{key}");
    }
    // What they look for.
    assert_eq!(html.matches("id=\"new-request\"").count(), 1);
    let filters = html.split("id=\"filters\"").nth(1).unwrap();
    assert!(
        filters
            .split("</form>")
            .next()
            .unwrap()
            .contains("name=\"q\"")
    );
}

async fn sorts_requests_and_users(app: &App) {
    let (_, editor) = new_user(app, "sorts@example.com", Role::Editor).await;
    for (title, more) in [
        ("one", "priority=low&due=2090-03-01"),
        ("two", "priority=urgent"),
        ("three", "priority=normal&due=2090-01-01"),
    ] {
        let body = format!("title=Sorted+{title}&description=x&{more}");
        let r = submit(app, "POST", "/requests", &editor, &body).await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let order = async |sort: &str| {
        let url = format!("/requests?q=Sorted&sort={sort}");
        let request = Request::get(url).header("cookie", &editor);
        let html = text(call(&app.router, request.body(Body::empty()).unwrap()).await).await;
        let found = html.split("Sorted ").skip(1);
        found
            .map(|t| t.split('<').next().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    for (sort, expected) in [
        ("", ["two", "three", "one"]),
        ("nonsense;--", ["two", "three", "one"]),
        ("number", ["one", "two", "three"]),
        ("-number", ["three", "two", "one"]),
        ("priority", ["one", "three", "two"]),
        ("-priority", ["two", "three", "one"]),
        // Without a date, always at the end.
        ("due", ["three", "one", "two"]),
        ("-due", ["one", "three", "two"]),
        ("status", ["three", "two", "one"]),
        ("-requester", ["three", "two", "one"]),
        ("assignee", ["three", "two", "one"]),
    ] {
        assert_eq!(order(sort).await, expected, "{sort}");
    }
    let (_, up) = view(app, "/users?sort=email").await;
    let (_, down) = view(app, "/users?sort=-email").await;
    let first = |html: &str| html.find("sorts@example.com") < html.find(&format!(">{EMAIL}<"));
    assert!(first(&up) && !first(&down));
}

async fn creates_edits_and_deletes(app: &App) {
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

    let change =
        form("PUT", "/customers/21").body("name=Zulema&email=z%40example.com&version=1".into());
    assert_eq!(send(app, change.unwrap()).await.0, StatusCode::OK);
    let (_, html) = view(app, "/customers?q=zulema").await;
    assert!(html.contains("Inactive"));

    let delete = || form("DELETE", "/customers/21").body(Body::empty()).unwrap();
    assert_eq!(send(app, delete()).await.0, StatusCode::OK);
    assert_eq!(send(app, delete()).await.0, StatusCode::NOT_FOUND);
    assert_eq!(view(app, "/customers/21").await.0, StatusCode::NOT_FOUND);
}

async fn deletes_several_customers(app: &App) {
    let (_, viewer) = new_user(app, "several.v@example.com", Role::Viewer).await;
    let post = async |cookie: &str, body: &str| {
        let r = submit(app, "POST", "/customers/delete", cookie, body).await;
        (r.status(), header(&r, "hx-trigger"))
    };
    for name in ["Bulk+1", "Bulk+2", "Bulk+3"] {
        let body = format!("name={name}&email=b%40example.com&active=true");
        let r = submit(app, "POST", "/customers", &app.cookie, &body).await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let ids = async || {
        let (_, html) = view(app, "/customers?q=Bulk").await;
        let found = html.split("name=\"id\" value=\"").skip(1);
        found
            .map(|t| t.split('"').next().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let all = ids().await;
    assert_eq!(all.len(), 3);
    let two = format!("id={}&id={}&id=x", all[0], all[1]);
    assert_eq!(post(&viewer, &two).await.0, StatusCode::FORBIDDEN);
    assert_eq!(ids().await.len(), 3);
    let (status, done) = post(&app.cookie, &two).await;
    assert_eq!(status, StatusCode::OK);
    assert!(done.contains("2 customers were deleted") && done.contains("customers-changed"));
    assert_eq!(ids().await, all[2..]);
    // One of them isn't there any more.
    let rest = format!("id={}&id={}", all[0], all[2]);
    assert!(
        post(&app.cookie, &rest)
            .await
            .1
            .contains("Bulk 3 was deleted")
    );
    assert!(post(&app.cookie, &rest).await.1.contains("already deleted"));
    let many = "id=1&".repeat(9);
    for wrong in ["", "id=x", many.trim_end_matches('&')] {
        assert_eq!(post(&app.cookie, wrong).await.0, StatusCode::BAD_REQUEST);
    }
}

async fn imports_customers(app: &App) {
    let (_, viewer) = new_user(app, "imports.v@example.com", Role::Viewer).await;
    let import = async |cookie: &str, text: &str| {
        let body = serde_urlencoded::to_string([("text", text)]).unwrap();
        submit(app, "POST", "/customers/import", cookie, &body).await
    };
    let found = async || {
        let (_, html) = view(app, "/customers?q=Imported").await;
        html.matches("name=\"id\"").count()
    };
    let wrong = "Imported A\timp.a@example.com\nImported B\tnothing";
    let r = import(&app.cookie, wrong).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let html = text(r).await;
    assert!(html.contains("Line 2: Enter a valid email") && html.contains("imp.a@example.com"));
    assert_eq!(found().await, 0);

    let right = "Imported Ñ's\timp.a@example.com\nImported B\timp.b@example.com";
    assert_eq!(import(&viewer, right).await.status(), StatusCode::FORBIDDEN);
    let r = import(&app.cookie, right).await;
    assert!(header(&r, "hx-trigger").contains("Customers added: 2."));
    let more = "Imported B\tIMP.B@example.com\nImported C\timp.c@example.com";
    let r = import(&app.cookie, more).await;
    assert!(header(&r, "hx-trigger").contains("added: 1. Already in the list: 1."));
    assert_eq!(found().await, 3);
    let (_, html) = view(app, "/customers?q=Imported+%C3%91").await;
    assert!(html.contains("Imported Ñ's") || html.contains("Imported Ñ&#39;s"));

    // As many as it accepts.
    let many = (0..500).map(|n| format!("Many {n}\tmany{n}@example.com\n"));
    let r = import(&app.cookie, &many.collect::<String>()).await;
    assert!(header(&r, "hx-trigger").contains("Customers added: 500."));
    let (_, html) = view(app, "/customers?q=many499").await;
    assert!(html.contains("Many 499"));
}

async fn notices_simultaneous_edits(app: &App) {
    let edit = async |name: &str, version: i32| {
        let body = format!("name={name}&email=n%40example.com&version={version}");
        let r = submit(app, "PUT", "/customers/5", &app.cookie, &body).await;
        (r.status(), text(r).await)
    };
    let (_, html) = view(app, "/customers/5").await;
    assert!(html.contains(r#"name="version" value="1""#));
    let (one, two) = tokio::join!(edit("One", 1), edit("Two", 1));
    let (saved, mine, (status, html)) = if one.0 == StatusCode::OK {
        ("One", "Two", two)
    } else {
        ("Two", "One", one)
    };
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(app.db.get_customer(5).await.unwrap().name, saved);
    // It shows both, and saving again is a decision.
    assert!(html.contains(&format!("It now says: {saved}, n@example.com, inactive")));
    assert!(html.contains(&format!(r#"value="{mine}""#)));
    assert!(html.contains(r#"name="version" value="2""#));
    assert_eq!(edit(mine, 2).await.0, StatusCode::OK);
    assert_eq!(app.db.get_customer(5).await.unwrap().name, mine);

    // If it was deleted, there is nothing to replace.
    let r = submit(
        app,
        "PUT",
        "/customers/999",
        &app.cookie,
        "name=X&email=x%40x.com",
    )
    .await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
}

async fn returns_form_errors(app: &App) {
    let request = form("POST", "/customers")
        .body("name=+&email=bad".into())
        .unwrap();
    let (status, trigger, html) = send(app, request).await;
    assert_eq!(
        (status, trigger.as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "")
    );
    assert!(html.contains("Enter a name.") && html.contains("value=\"bad\""));
    // Missing, repeated, unknown or unreadable: always the form, never an error of the server.
    let huge = format!("name={}&email=x%40x.com", "a".repeat(100_000));
    for body in [
        "",
        "name=%00%1B&email=x%40x.com",
        "name=%FF%&&=&email=&email=x%40x.com",
        "version=x&active=maybe&other=1",
        &huge,
    ] {
        let r = submit(app, "POST", "/customers", &app.cookie, body).await;
        assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert!(text(r).await.contains("class=\"error\""));
    }
}

async fn rejects_cross_site_requests(app: &App) {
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

async fn serves_assets_and_components(app: &App) {
    for url in [
        "/_zingy/htmx.js",
        "/_zingy/zingy.js",
        "/_zingy/zingy.css",
        "/components",
    ] {
        let request = Request::get(url).header("cookie", &app.cookie);
        let r = call(&app.router, request.body(Body::empty()).unwrap()).await;
        assert_eq!(r.status(), StatusCode::OK, "{url}");
        assert!(r.headers().contains_key("content-security-policy"));
    }
}

async fn chooses_from_a_list(app: &App) {
    let (status, list) = view(app, "/components/orders").await;
    assert_eq!(status, StatusCode::OK);
    assert!(list.contains("Choose one") && !list.contains("aria-current=\"true\""));
    // Reloading, or without JavaScript: the list too, with it marked.
    let url = "/components/orders?number=2";
    let (_, page) = view(app, url).await;
    assert!(page.starts_with("<!DOCTYPE html>") && page.contains("Two laptops"));
    assert!(page.contains("aria-current=\"true\">Office chair</a>"));
    assert!(page.contains("Waiting for the supplier."));
    let htmx = || Request::get(url).header("hx-request", "true");
    let (_, _, detail) = send(app, htmx().body(Body::empty()).unwrap()).await;
    assert!(detail.starts_with("<section") && detail.contains("Waiting for the supplier."));
    assert!(!detail.contains("Two laptops"));
    let back = htmx().header("hx-history-restore-request", "true");
    let (_, _, page) = send(app, back.body(Body::empty()).unwrap()).await;
    assert!(page.starts_with("<!DOCTYPE html>"));
    for number in [0, 4] {
        let url = format!("/components/orders?number={number}");
        assert_eq!(view(app, &url).await.0, StatusCode::NOT_FOUND);
    }
}

async fn answers_the_notices(app: &App) {
    // Other tests may be adding some at the same time.
    let count = async || {
        let (status, html) = view(app, "/components/notices").await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("Welcome to Zingy") && html.contains("hx-swap-oob=\"true\""));
        let (before, _) = html.split_once(" new</span>").unwrap();
        let (_, count) = before.rsplit_once(": ").unwrap();
        count.parse::<u64>().unwrap()
    };
    let before = count().await;
    let r = submit(app, "POST", "/components/notices", &app.cookie, "").await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(header(&r, "hx-trigger").contains("example-notices"));
    // So that the pages that are open know it too.
    assert!(header(&r, "zingy-announced").starts_with("example-notices="));
    assert!(count().await > before);
    let (_, page) = view(app, "/components").await;
    assert!(page.contains("hx-trigger=\"example-notices from:body\""));
}

async fn edits_many_rows(app: &App) {
    let send = async |body: &str| {
        let r = submit(app, "POST", "/components/prices", &app.cookie, body).await;
        (r.status(), header(&r, "hx-trigger"), text(r).await)
    };
    // Those of number 11 are right, and those of 12 aren't.
    let right = "version%5B11%5D=1&price%5B11%5D=50&state%5B11%5D=sale&note%5B11%5D=";
    let wrong = "version%5B12%5D=1&price%5B12%5D=3x&state%5B12%5D=hidden&note%5B12%5D=%3Cb%3E";
    let (status, _, html) = send(&format!("{right}&{wrong}")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(html.matches("aria-invalid").count(), 1);
    assert!(html.contains("value=\"3x\"") && html.contains("data-saved=\"320\""));
    assert!(html.contains("value=\"50\"") && html.contains("data-saved=\"45\""));
    assert!(html.contains("&lt;b&gt;") && html.contains("data-saved=\"sale\""));
    let (status, toast, html) = send(right).await;
    assert_eq!(status, StatusCode::OK);
    assert!(toast.contains("received: 1.") && !html.contains("data-saved"));
    // Without changes, nothing is sent.
    let (status, toast, _) = send("").await;
    assert_eq!(status, StatusCode::OK);
    assert!(toast.contains("received: 0."), "{toast}");
}

async fn filters_from_the_side(app: &App) {
    let htmx = async |query: &str| {
        let url = format!("/components/facets?{query}");
        let request = Request::get(url).header("hx-request", "true");
        send(app, request.body(Body::empty()).unwrap()).await.2
    };
    let html = htmx("q=&kind=Chairs&kind=Lamps&price=low").await;
    assert!(html.starts_with("<div id=\"products\">"));
    assert_eq!(html.matches(" checked").count(), 2);
    // The three found, and the title.
    assert_eq!(html.matches("<tr>").count(), 4);
    // Each group is counted without its own filter.
    assert!(html.contains("<span>Desks</span> <span class=\"count\">0</span>"));
    assert!(html.contains("<span>Stands</span> <span class=\"count\">1</span>"));
    assert!(html.contains("<span>More than $ 50</span> <span class=\"count\">1</span>"));
    assert!(
        html.contains(
            "href=\"/components/facets?q=&amp;price=high&amp;kind=Chairs&amp;kind=Lamps\""
        )
    );
    assert!(html.contains("data-clear=\"kind price\">Clear all"));
    // One of those behind the button.
    let html = htmx("kind=Cabinets").await;
    assert!(html.contains("id=\"product-filters-more-kind\" open>"));
    let (status, page) = view(app, "/components/facets?q=%3Clamp%3E&price=other").await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.starts_with("<!DOCTYPE html>") && page.contains("value=\"&lt;lamp&gt;\""));
    assert!(page.contains("No data"));
}

async fn saves_tasks(app: &App) {
    // Anyone who has signed in may do it.
    let (_, viewer) = new_user(app, "tasks.v@example.com", Role::Viewer).await;
    let send = async |method: &str, url: &str, body: &str| {
        let r = submit(app, method, url, &viewer, body).await;
        (r.status(), text(r).await)
    };
    let url = "/components/tasks";
    let (status, html) = send("POST", url, "text=+Buy+%3Cmilk%3E+").await;
    assert_eq!(status, StatusCode::OK);
    assert!(html.starts_with("<li class=\"todo-item\">") && html.contains(">Buy &lt;milk&gt;<"));
    let (_, own) = html.split_once("hx-put=\"").unwrap();
    let (own, _) = own.split_once('"').unwrap();
    // Other tests don't touch this one.
    let is_done = async || {
        let (_, page) = view(app, "/components").await;
        let (before, _) = page.split_once(&format!("hx-put=\"{own}\"")).unwrap();
        let (_, input) = before.rsplit_once("<input").unwrap();
        input.contains(" checked")
    };
    assert!(!is_done().await);
    // Twice is the same as once.
    for (body, done) in [("done=true", true), ("done=true", true), ("", false)] {
        let (status, _) = send("PUT", own, body).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(is_done().await, done);
    }
    for _ in 0..2 {
        assert_eq!(send("DELETE", own, "").await.0, StatusCode::NO_CONTENT);
    }
    assert!(!view(app, "/components").await.1.contains(own));
    let (status, _) = send("PUT", own, "done=true").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for text in ["", "++", &"a".repeat(101)] {
        let (status, html) = send("POST", url, &format!("text={text}")).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(!html.is_empty() && !html.contains('<'), "{html}");
    }
}

async fn counts_votes(app: &App) {
    let (_, viewer) = new_user(app, "votes.v@example.com", Role::Viewer).await;
    let vote = async |url: &str, body: &str| {
        let r = submit(app, "POST", url, &viewer, body).await;
        assert_eq!(r.status(), StatusCode::OK);
        text(r).await
    };
    let useful = "/components/useful";
    for (body, saved, pressed) in [
        ("vote=yes", "yes", 1),
        ("vote=yes", "yes", 1),
        ("vote=no", "no", 1),
        ("vote=", "", 0),
        ("vote=other", "", 0),
    ] {
        let html = vote(useful, body).await;
        assert!(html.starts_with("<div class=\"votes row\""));
        assert!(html.contains(&format!("data-saved=\"{saved}\"")), "{body}");
        assert_eq!(html.matches("aria-pressed=\"true\"").count(), pressed);
    }
    let like = "/components/like";
    assert!(vote(like, "vote=yes").await.contains("data-saved=\"yes\""));
    // It has no such button.
    assert!(vote(like, "vote=no").await.contains("data-saved=\"\""));
}

async fn receives_a_form_in_steps(app: &App) {
    let send = async |body: &str| {
        let r = submit(app, "POST", "/components/party", &app.cookie, body).await;
        (r.status(), header(&r, "hx-trigger"), text(r).await)
    };
    let (status, _, html) = send("name=Party&starts=&notes=%3Cb%3E").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    // Only the second step has an error, and what was typed in the others is still there.
    assert_eq!(html.matches("aria-invalid").count(), 1);
    assert!(html.contains("value=\"Party\"") && html.contains("&lt;b&gt;"));
    let (status, toast, _) = send("name=Party&starts=2026-12-22T15%3A04Z&notes=").await;
    assert_eq!(status, StatusCode::OK);
    assert!(toast.contains("2026-12-22T15:04Z"), "{toast}");
}

async fn treats_special_characters_as_text(app: &App) {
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

async fn requires_signing_in(app: &App) {
    assert_eq!(visit(app, "/health", "").await, StatusCode::OK);
    let expired = session(&app.db, Duration::ZERO).await;
    for cookie in ["", "__Host-session=", "__Host-session=0000", &expired] {
        for url in ["/", "/customers", "/customers/1", "/components"] {
            let request = Request::get(url)
                .header("cookie", cookie)
                .body(Body::empty());
            let r = call(&app.router, request.unwrap()).await;
            assert_eq!(
                (
                    r.status(),
                    header(&r, "location").split('?').next().unwrap()
                ),
                (StatusCode::SEE_OTHER, "/login")
            );
        }
        let request = form("DELETE", "/customers/2")
            .header("cookie", cookie)
            .header("hx-request", "true");
        let r = call(&app.router, request.body(Body::empty()).unwrap()).await;
        assert_eq!(header(&r, "hx-redirect"), "/login");
    }
    assert_eq!(
        view(app, "/customers/2").await.0,
        StatusCode::OK,
        "it was not deleted"
    );
}

async fn signs_in_and_out(app: &App) {
    let login = async |email: &str, password: &str| {
        let body = format!("email={email}&password={password}");
        call(
            &app.router,
            form("POST", "/login").body(body.into()).unwrap(),
        )
        .await
    };
    let correct = PASSWORD.replace(' ', "+");
    // The response doesn't reveal whether the account exists.
    for email in [EMAIL, "nobody@example.com"] {
        let r = login(email, "wrong").await;
        assert_eq!(
            (r.status(), header(&r, "set-cookie").as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, "")
        );
        let html = text(r).await;
        assert!(html.contains("Wrong email or password.") && !html.contains("value=\"wrong\""));
    }

    let r = login("TEST@example.com", &correct).await;
    assert_eq!(header(&r, "hx-redirect"), "/");
    let cookie = header(&r, "set-cookie");
    assert!(cookie.ends_with("; Path=/; Max-Age=43200; Secure; HttpOnly; SameSite=Lax"));
    let cookie = cookie_pair(&cookie);
    let visit = async || {
        let request = Request::get("/customers")
            .header("cookie", &cookie)
            .body(Body::empty());
        call(&app.router, request.unwrap()).await
    };
    let r = visit().await;
    assert_eq!(
        (r.status(), header(&r, "cache-control").as_str()),
        (StatusCode::OK, "no-store")
    );
    assert!(text(r).await.contains("Sign out"));

    let logout = form("POST", "/logout")
        .header("cookie", &cookie)
        .body(Body::empty());
    let r = call(&app.router, logout.unwrap()).await;
    assert!(header(&r, "set-cookie").contains("Max-Age=0"));
    // The old cookie is useless, even if someone kept a copy.
    assert_eq!(visit().await.status(), StatusCode::SEE_OTHER);
}

async fn limits_sign_in_attempts(app: &App) {
    // With its own person, so that it doesn't block the other checks.
    let router = router(&app.db);
    let email = "limits@example.com";
    new_user(app, email, Role::Viewer).await;
    let body = format!("email={email}&password=wrong");
    let status = async |body: String| {
        call(&router, form("POST", "/login").body(body.into()).unwrap())
            .await
            .status()
    };
    for _ in 0..10 {
        assert_eq!(status(body.clone()).await, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let correct = format!("email={email}&password={}", PASSWORD.replace(' ', "+"));
    assert_eq!(status(correct.clone()).await, StatusCode::TOO_MANY_REQUESTS);

    // From another address, behind the proxy, the owner can still sign in.
    let from = async |address: &str, body: &str| {
        let mut request = form("POST", "/login")
            .header("x-forwarded-for", address)
            .body(body.to_owned().into())
            .unwrap();
        let proxy: std::net::SocketAddr = "127.0.0.1:1".parse().unwrap();
        request
            .extensions_mut()
            .insert(axum::extract::ConnectInfo(proxy));
        call(&router, request).await.status()
    };
    assert_eq!(from("203.0.113.1", &correct).await, StatusCode::OK);
    // Many addresses against one account are stopped too.
    let mut last = StatusCode::OK;
    for n in 0..51 {
        last = from(&format!("198.51.100.{n}"), &body).await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

/// Submits a form with a cookie, or without one if it is empty.
async fn submit(app: &App, method: &str, url: &str, cookie: &str, body: &str) -> Response {
    let request = form(method, url).header("cookie", cookie);
    call(&app.router, request.body(body.to_owned().into()).unwrap()).await
}

async fn visit(app: &App, url: &str, cookie: &str) -> StatusCode {
    let request = Request::get(url)
        .header("cookie", cookie)
        .body(Body::empty());
    call(&app.router, request.unwrap()).await.status()
}

/// Creates a user with a password and returns them with a session.
async fn new_user(app: &App, email: &str, role: Role) -> (User, String) {
    let id = app
        .db
        .create_user("Someone", email, role)
        .await
        .unwrap()
        .unwrap();
    let hash = hash_password(PASSWORD.into()).await.unwrap();
    app.db.set_password(id, &hash, None).await.unwrap();
    let cookie = sign_in(app, email, "only+for+tests").await.unwrap();
    (app.db.get_user(id).await.unwrap(), cookie)
}

async fn sign_in(app: &App, email: &str, password: &str) -> Option<String> {
    let body = format!("email={email}&password={password}");
    let r = submit(app, "POST", "/login", "", &body).await;
    (r.status() == StatusCode::OK).then(|| cookie_pair(&header(&r, "set-cookie")))
}

/// Takes the token out of the page that shows a password link.
fn link_token(html: &str) -> String {
    let (_, rest) = html
        .split_once("https://zingy.test/password?token=")
        .expect("a link");
    rest.split('<').next().unwrap().into()
}

async fn invites_users(app: &App) {
    let body = "name=Eva&email=eva%40example.com&role=editor";
    let r = submit(app, "POST", "/users", &app.cookie, body).await;
    assert_eq!(header(&r, "hx-trigger"), r#"{"users-changed":true}"#);
    let token = link_token(&text(r).await);
    let r = submit(
        app,
        "POST",
        "/users",
        &app.cookie,
        &body.replace("eva", "EVA"),
    )
    .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    assert!(text(r).await.contains("already a user"));
    let r = submit(
        app,
        "POST",
        "/users",
        &app.cookie,
        "name=X&email=x%40x.com&role=root",
    )
    .await;
    assert!(text(r).await.contains("Choose a role."));

    // Without a password there is no way in, not even with an empty one.
    assert!(sign_in(app, "eva@example.com", "").await.is_none());
    let page = format!("/password?token={token}");
    assert_eq!(visit(app, &page, "").await, StatusCode::OK);
    assert_eq!(
        visit(app, "/password?token=guess", "").await,
        StatusCode::NOT_FOUND
    );
    let short = format!("token={token}&password=short&repeat=short");
    let r = submit(app, "POST", "/password", "", &short).await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // A new link replaces the previous one, and each works only once.
    let (eva, _) = app.db.find_login("eva@example.com").await.unwrap().unwrap();
    let r = submit(
        app,
        "POST",
        &format!("/users/{}/link", eva.id),
        &app.cookie,
        "",
    )
    .await;
    let new_token = link_token(&text(r).await);
    assert_eq!(visit(app, &page, "").await, StatusCode::NOT_FOUND);
    let body = format!("token={new_token}&password=evas+password&repeat=evas+password");
    let (a, b) = tokio::join!(
        submit(app, "POST", "/password", "", &body),
        submit(app, "POST", "/password", "", &body)
    );
    let mut statuses = [a.status().as_u16(), b.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 404]);
    assert!(
        sign_in(app, "eva@example.com", "evas+password")
            .await
            .is_some()
    );

    let expired = zingy::auth::digest("expired");
    app.db
        .create_password_link(&expired, eva.id, Duration::ZERO)
        .await
        .unwrap();
    assert_eq!(
        visit(app, "/password?token=expired", "").await,
        StatusCode::NOT_FOUND
    );
}

async fn respects_roles(app: &App) {
    let (_, viewer) = new_user(app, "viewer@example.com", Role::Viewer).await;
    let (_, editor) = new_user(app, "editor@example.com", Role::Editor).await;
    let (ok, forbidden) = (StatusCode::OK, StatusCode::FORBIDDEN);
    for (url, for_viewer, for_editor) in [
        ("/customers", ok, ok),
        ("/account", ok, ok),
        ("/customers/new", forbidden, ok),
        ("/customers/2", forbidden, ok),
        ("/users", forbidden, forbidden),
        ("/users/new", forbidden, forbidden),
        ("/users/1", forbidden, forbidden),
    ] {
        assert_eq!(visit(app, url, &viewer).await, for_viewer, "viewer {url}");
        assert_eq!(visit(app, url, &editor).await, for_editor, "editor {url}");
        assert_eq!(visit(app, url, &app.cookie).await, ok, "admin {url}");
    }
    let customer = "name=Changed&email=c%40example.com&version=1";
    let user = "name=Me&email=me%40example.com&role=admin&active=true";
    for (method, url, body) in [
        ("POST", "/customers", customer),
        ("PUT", "/customers/2", customer),
        ("DELETE", "/customers/2", ""),
        ("POST", "/users", user),
        ("PUT", "/users/1", user),
        ("POST", "/users/1/link", ""),
    ] {
        let r = submit(app, method, url, &viewer, body).await;
        assert_eq!(r.status(), forbidden, "viewer {method} {url}");
        if url.starts_with("/users") {
            let r = submit(app, method, url, &editor, body).await;
            assert_eq!(r.status(), forbidden, "editor {method} {url}");
        }
    }
    let r = submit(app, "PUT", "/customers/2", &editor, customer).await;
    assert_eq!(r.status(), ok);
}

async fn organizes_requests(app: &App) {
    let (_, viewer) = new_user(app, "viewer.o@example.com", Role::Viewer).await;
    let (ok, invalid) = (StatusCode::OK, StatusCode::UNPROCESSABLE_ENTITY);
    let post =
        async |url: &str, cookie: &str, body: &str| submit(app, "POST", url, cookie, body).await;

    // Categories: only administrators, without repeating names.
    assert_eq!(
        visit(app, "/categories", &viewer).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post("/categories", &viewer, "name=IT").await.status(),
        StatusCode::FORBIDDEN
    );
    for (body, status) in [
        ("name=IT", ok),
        ("name=it", invalid),
        ("name=+", invalid),
        ("name=HR", ok),
    ] {
        assert_eq!(
            post("/categories", &app.cookie, body).await.status(),
            status,
            "{body}"
        );
    }
    let categories = app.db.list_categories().await.unwrap();
    let id = |name: &str| categories.iter().find(|c| c.name == name).unwrap().id;
    let (it, hr) = (id("IT"), id("HR"));
    let rename = async |body: &str| {
        submit(app, "PUT", &format!("/categories/{hr}"), &app.cookie, body)
            .await
            .status()
    };
    assert_eq!(rename("name=it&active=true").await, invalid);
    assert_eq!(rename("name=hr&active=true").await, ok);

    // In the list itself, without changing whether it is offered.
    let url = format!("/categories/{hr}/name");
    assert_eq!(rename("name=hr").await, ok);
    let r = submit(app, "PUT", &url, &viewer, "name=x").await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = submit(app, "PUT", &url, &app.cookie, "name=it").await;
    assert_eq!(r.status(), invalid);
    let html = text(r).await;
    assert!(html.contains(">hr</button>") && html.contains("value=\"it\""));
    let r = submit(app, "PUT", &url, &app.cookie, "name=+HR&active=true").await;
    assert_eq!(r.status(), ok);
    let categories = app.db.list_categories().await.unwrap();
    let renamed = categories.iter().find(|c| c.id == hr).unwrap();
    assert!(renamed.name == "HR" && !renamed.active);
    assert_eq!(rename("name=HR&active=true").await, ok);

    let today = chrono::Local::now().date_naive();
    let tomorrow = today + chrono::Days::new(1);
    let yesterday = today - chrono::Days::new(1);
    let send = async |title: &str, rest: &str| {
        let r = post(
            "/requests",
            &viewer,
            &format!("title={title}&description=x&{rest}"),
        )
        .await;
        header(&r, "hx-redirect")
            .rsplit('/')
            .next()
            .unwrap()
            .parse::<i32>()
            .ok()
    };
    for wrong in [
        "priority=huge".to_owned(),
        "priority=low&category=999999".into(),
        "priority=low&due=2026-02-30".into(),
        format!("priority=low&due={yesterday}"),
    ] {
        assert_eq!(send("Wrong", &wrong).await, None, "{wrong}");
    }
    let low = send("Zlow", &format!("priority=low&category={hr}&due={today}"))
        .await
        .unwrap();
    let later = send("Zlater", "priority=urgent").await.unwrap();
    let soon = send(
        "Zsoon",
        &format!("priority=urgent&category={it}&due={tomorrow}"),
    )
    .await
    .unwrap();
    let request = app.db.get_request(soon).await.unwrap();
    assert_eq!(
        (request.category.as_deref(), request.due),
        (Some("IT"), Some(tomorrow))
    );

    // The most urgent first and, among them, the one with the closest date.
    let found = async |query: &str| {
        let request = Request::get(format!("/requests?q=z&{query}")).header("cookie", &viewer);
        let html = text(call(&app.router, request.body(Body::empty()).unwrap()).await).await;
        let mut ids = [low, later, soon].map(|id| (html.find(&format!("\"/requests/{id}\"")), id));
        ids.sort();
        ids.iter()
            .filter(|(at, _)| at.is_some())
            .map(|(_, id)| *id)
            .collect::<Vec<_>>()
    };
    assert_eq!(found("").await, [soon, later, low]);
    assert_eq!(found("priority=urgent").await, [soon, later]);
    assert_eq!(found(&format!("category={hr}")).await, [low]);
    assert_eq!(found("view=overdue").await, [0; 0]);

    // An editor can leave it overdue, and closing it is enough for it not to be.
    let handle = async |body: String| {
        submit(app, "PUT", &format!("/requests/{low}"), &app.cookie, &body)
            .await
            .status()
    };
    let base = format!("assigned_to=&priority=high&due={yesterday}&category={hr}");
    // Its category stays even if it is no longer offered.
    assert_eq!(rename("name=HR").await, ok);
    assert_eq!(
        send("Wrong", &format!("priority=low&category={hr}")).await,
        None
    );
    assert_eq!(handle(format!("status=open&version=1&{base}")).await, ok);
    assert_eq!(found("view=overdue").await, [low]);
    let entries = app.db.request_entries(low).await.unwrap();
    assert_eq!(
        entries[0].text,
        format!("Priority: Low → High. Needed by: {yesterday}")
    );
    assert_eq!(
        handle(format!("status=open&version=2&{base}x")).await,
        invalid
    );
    assert_eq!(handle(format!("status=done&version=2&{base}")).await, ok);
    assert_eq!(found("view=overdue").await, [0; 0]);
    assert_eq!(found("").await, [soon, later, low]);
}

async fn corrects_and_deletes_requests(app: &App) {
    let (_, mine) = new_user(app, "mine.c@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "other.c@example.com", Role::Viewer).await;
    let (_, editor) = new_user(app, "editor.c@example.com", Role::Editor).await;
    let (ok, invalid) = (StatusCode::OK, StatusCode::UNPROCESSABLE_ENTITY);
    let (forbidden, missing) = (StatusCode::FORBIDDEN, StatusCode::NOT_FOUND);
    let create = async || {
        let body = "title=Chair&description=Blue&priority=low";
        let r = submit(app, "POST", "/requests", &mine, body).await;
        header(&r, "hx-redirect")
    };
    let url = create().await;
    let id: i32 = url.rsplit('/').next().unwrap().parse().unwrap();
    let edit = async |cookie: &str, title: &str, version: i32| {
        let body = format!("title={title}&description=Red&priority=low&version={version}");
        let r = submit(app, "PUT", &format!("{url}/edit"), cookie, &body).await;
        (r.status(), text(r).await)
    };
    assert_eq!(visit(app, &format!("{url}/edit"), &mine).await, ok);
    assert_eq!(edit(&other, "Mine", 1).await.0, missing);
    assert_eq!(edit(&mine, "+", 1).await.0, invalid);
    assert_eq!(edit(&mine, "Desk", 1).await.0, ok);
    let entries = app.db.request_entries(id).await.unwrap();
    assert_eq!(entries[0].text, "Title: “Chair” → “Desk”. Details edited");
    let (status, html) = edit(&editor, "Table", 1).await;
    assert!(status == invalid && html.contains("“Desk”") && html.contains("value=\"Table\""));
    // The details are compared too, if they are not the same.
    assert!(!html.contains("class=\"diff\""));
    let body = "title=Table&description=Red%0D%0Alamp&priority=low&version=1";
    let r = submit(app, "PUT", &format!("{url}/edit"), &editor, body).await;
    assert!(text(r).await.contains("Red<ins>\nlamp</ins>"));
    assert_eq!(edit(&editor, "Table", 2).await.0, ok);

    // Once someone handles it, whoever asked for it can only comment.
    let body = "status=in_progress&assigned_to=&priority=low&version=3";
    assert_eq!(submit(app, "PUT", &url, &editor, body).await.status(), ok);
    assert_eq!(edit(&mine, "Late", 4).await.0, forbidden);
    let delete =
        async |url: &str, cookie: &str| submit(app, "DELETE", url, cookie, "").await.status();
    assert_eq!(delete(&url, &mine).await, forbidden);
    assert_eq!(delete(&url, &editor).await, forbidden);
    assert!(!app.db.delete_request(id, true).await.unwrap());
    assert_eq!(delete(&url, &app.cookie).await, ok);
    assert_eq!(visit(app, &url, &app.cookie).await, missing);
    assert!(app.db.request_entries(id).await.unwrap().is_empty());
    // Someone commenting at that very moment finds out that it is gone.
    let late = app.db.comment_request(id, 1, "late").await;
    assert!(matches!(late, Err(WebError::NotFound)));

    // Before that, they can delete it, and its number is not used again.
    let url = create().await;
    assert_eq!(delete(&url, &other).await, missing);
    assert_eq!(delete(&url, &mine).await, ok);
    assert_ne!(create().await, url);
}

/// Sends a file as a browser does.
async fn attach(app: &App, url: &str, cookie: &str, name: &str, content: &[u8]) -> Response {
    let mut body = format!(
        "--X\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\r\n"
    )
    .into_bytes();
    body.extend(content);
    body.extend(b"\r\n--X--\r\n");
    let request = form("POST", &format!("{url}/files")).header("cookie", cookie);
    let mut request = request.body(Body::from(body)).unwrap();
    let kind = "multipart/form-data; boundary=X".parse().unwrap();
    request.headers_mut().insert("content-type", kind);
    call(&app.router, request).await
}

/// Only what really is a picture can be seen in the page, whatever its name says.
async fn shows_pictures(app: &App) {
    let (_, mine) = new_user(app, "mine.p@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "other.p@example.com", Role::Viewer).await;
    let body = "title=Pictures&description=See+https://a.cl/%3Cb%3E.&priority=low";
    let r = submit(app, "POST", "/requests", &mine, body).await;
    let url = header(&r, "hx-redirect");
    let id: i32 = url.rsplit('/').next().unwrap().parse().unwrap();
    let script = b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>";
    for (name, content) in [
        ("a.PNG", &b"\x89PNG\r\n\x1a\n..."[..]),
        ("b.txt", b"GIF89a"),
        ("c.png", script),
    ] {
        let r = attach(app, &url, &mine, name, content).await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let get = async |url: &str, cookie: &str| {
        let request = Request::get(url).header("cookie", cookie);
        call(&app.router, request.body(Body::empty()).unwrap()).await
    };
    let html = text(get(&url, &mine).await).await;
    assert!(html.contains("<a href=\"https://a.cl/\" target"));
    for file in app.db.list_attachments(id).await.unwrap() {
        let picture = format!("{url}/files/{}/picture", file.id);
        assert_eq!(html.contains(&picture), file.name != "b.txt");
        let r = get(&picture, &mine).await;
        let (status, kind) = match file.name.as_str() {
            "a.PNG" => (StatusCode::OK, "image/png"),
            "b.txt" => (StatusCode::OK, "image/gif"),
            _ => (StatusCode::NOT_FOUND, ""),
        };
        assert_eq!(r.status(), status, "{}", file.name);
        if status == StatusCode::OK {
            assert_eq!(header(&r, "content-type"), kind);
        }
        assert_eq!(get(&picture, &other).await.status(), StatusCode::NOT_FOUND);
    }
}

/// Each file with its size, who added it and what whoever looks can do with it.
async fn lists_files(app: &App) {
    let (_, mine) = new_user(app, "mine.l@example.com", Role::Viewer).await;
    let (_, editor) = new_user(app, "editor.l@example.com", Role::Editor).await;
    let body = "title=List&description=x&priority=low";
    let r = submit(app, "POST", "/requests", &mine, body).await;
    let url = header(&r, "hx-redirect");
    let page = async |cookie: &str| {
        let request = Request::get(&url).header("cookie", cookie);
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    assert!(!page(&mine).await.contains("file-list"));
    for (name, content) in [("a.png", vec![0; 1_258_291]), ("b.txt", vec![0; 2048])] {
        let r = attach(app, &url, &mine, name, &content).await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let id: i32 = url.rsplit('/').next().unwrap().parse().unwrap();
    let files = app.db.list_attachments(id).await.unwrap();
    let (html, theirs) = (page(&mine).await, page(&editor).await);
    assert!(html.contains("1.2 MB · ") && html.contains("2 KB · "));
    for file in files {
        let link = format!("<a href=\"{url}/files/{}\">{}</a>", file.id, file.name);
        assert!(html.contains(&link) && theirs.contains(&link));
        let delete = format!("aria-label=\"Delete {}\"", file.name);
        assert!(html.contains(&delete) && !theirs.contains(&delete));
    }
}

/// With an antivirus, only what it has looked at is kept.
#[tokio::test]
async fn keeps_no_viruses() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let db = Database::in_memory();
    let mut state = crate::AppState::new(db.clone(), "https://zingy.test/");
    let clamd = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = clamd.local_addr().unwrap().to_string();
    state.antivirus = Some(zingy::Antivirus::new(&address));
    // It answers these, one per file, and then it isn't there any more.
    let answers = tokio::spawn(async move {
        for answer in [&b"stream: OK\0"[..], b"stream: Eicar FOUND\0", b"? ERROR\0"] {
            let (mut stream, _) = clamd.accept().await.unwrap();
            let mut received = Vec::new();
            while !received.ends_with(&[0; 4]) {
                assert!(stream.read_buf(&mut received).await.unwrap() > 0);
            }
            stream.write_all(answer).await.unwrap();
        }
    });
    let app = App {
        router: crate::routes(state),
        db,
        cookie: String::new(),
    };
    let (_, mine) = new_user(&app, "mine.v@example.com", Role::Viewer).await;
    let body = "title=Files&description=x&priority=low";
    let r = submit(&app, "POST", "/requests", &mine, body).await;
    let url = header(&r, "hx-redirect");
    for (name, status, says) in [
        ("clean.txt", StatusCode::OK, "Add a file"),
        ("virus.txt", StatusCode::UNPROCESSABLE_ENTITY, "has a virus"),
        (
            "strange.txt",
            StatusCode::UNPROCESSABLE_ENTITY,
            "Try again later",
        ),
        (
            "alone.txt",
            StatusCode::UNPROCESSABLE_ENTITY,
            "Try again later",
        ),
    ] {
        let r = attach(&app, &url, &mine, name, b"content").await;
        assert_eq!(r.status(), status, "{name}");
        assert!(text(r).await.contains(says), "{name}");
    }
    answers.await.unwrap();
    let id: i32 = url.rsplit('/').next().unwrap().parse().unwrap();
    let files = app.db.list_attachments(id).await.unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "clean.txt");
}

async fn attaches_files(app: &App) {
    let (_, mine) = new_user(app, "mine.f@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "other.f@example.com", Role::Viewer).await;
    let (_, editor) = new_user(app, "editor.f@example.com", Role::Editor).await;
    let (ok, invalid) = (StatusCode::OK, StatusCode::UNPROCESSABLE_ENTITY);
    let (forbidden, missing) = (StatusCode::FORBIDDEN, StatusCode::NOT_FOUND);
    let body = "title=Files&description=x&priority=low";
    let url = header(
        &submit(app, "POST", "/requests", &mine, body).await,
        "hx-redirect",
    );
    let id: i32 = url.rsplit('/').next().unwrap().parse().unwrap();

    // The largest one allowed, with every possible byte, comes back the same.
    let large: Vec<u8> = (0..10 * 1024 * 1024)
        .map(|n: u32| (n ^ (n >> 8)) as u8)
        .collect();
    let r = attach(app, &url, &mine, "C:\\x\\año \u{202e}<b>.html", &large).await;
    assert_eq!(
        (
            r.status(),
            header(&r, "hx-trigger").contains("request-changed")
        ),
        (ok, true)
    );
    let files = app.db.list_attachments(id).await.unwrap();
    assert_eq!(
        (files[0].name.as_str(), files[0].size as usize),
        ("año <b>.html", large.len())
    );
    let file = format!("{url}/files/{}", files[0].id);
    let get = async |url: &str, cookie: &str| {
        let request = Request::get(url).header("cookie", cookie);
        call(&app.router, request.body(Body::empty()).unwrap()).await
    };
    let r = get(&file, &mine).await;
    assert_eq!(
        header(&r, "content-disposition"),
        "attachment; filename*=UTF-8''a%C3%B1o%20%3Cb%3E.html"
    );
    assert_eq!(header(&r, "content-type"), "application/octet-stream");
    assert_eq!(header(&r, "x-content-type-options"), "nosniff");
    assert!(to_bytes(r.into_body(), usize::MAX).await.unwrap() == large);
    let html = text(get(&url, &mine).await).await;
    assert!(html.contains("año &lt;b&gt;.html") && html.contains("10.0 MB"));

    // Nobody reaches the files of a request they can't see, not even through theirs.
    assert_eq!(get(&file, &other).await.status(), missing);
    assert_eq!(
        attach(app, &url, &other, "a.txt", b"a").await.status(),
        missing
    );
    let r = submit(app, "POST", "/requests", &other, body).await;
    let theirs = file.replace(&url, &header(&r, "hx-redirect"));
    assert_eq!(get(&theirs, &other).await.status(), missing);
    assert_eq!(
        submit(app, "DELETE", &theirs, &other, "").await.status(),
        missing
    );

    for (name, content) in [
        ("", &b"a"[..]),
        ("a.txt", b""),
        ("a.txt", &[&large[..], b"a"].concat()),
    ] {
        assert_eq!(
            attach(app, &url, &mine, name, content).await.status(),
            invalid
        );
    }
    let huge = vec![0; 12 * 1024 * 1024];
    let r = attach(app, &url, &mine, "a.txt", &huge).await;
    assert_eq!(r.status(), invalid);
    assert!(text(r).await.contains("up to 10 MB"));

    // Up to 20 files.
    for n in 2..=20 {
        assert_eq!(
            attach(app, &url, &editor, &format!("{n}.txt"), b"a")
                .await
                .status(),
            ok
        );
    }
    assert_eq!(
        attach(app, &url, &editor, "21.txt", b"a").await.status(),
        invalid
    );

    // Deleting them is for whoever added them and for administrators.
    let files = app.db.list_attachments(id).await.unwrap();
    let delete = async |n: usize, cookie: &str| {
        let url = format!("{url}/files/{}", files[n].id);
        submit(app, "DELETE", &url, cookie, "").await.status()
    };
    assert_eq!(delete(1, &mine).await, forbidden);
    assert_eq!(delete(0, &editor).await, forbidden);
    assert_eq!(delete(0, &mine).await, ok);
    assert_eq!(delete(0, &mine).await, missing);
    assert_eq!(delete(1, &app.cookie).await, ok);
    let entries = app.db.request_entries(id).await.unwrap();
    assert_eq!(entries[0].text, "File added: año <b>.html");
    assert_eq!(entries[21].text, "File deleted: 2.txt");

    // Deleting the request deletes them too.
    assert_eq!(submit(app, "DELETE", &url, &mine, "").await.status(), ok);
    assert!(app.db.list_attachments(id).await.unwrap().is_empty());
}

/// Signing in opens the page that was requested, but never another site's.
async fn returns_after_signing_in(app: &App) {
    let request = Request::get("/customers?q=a%26b&page=2")
        .body(Body::empty())
        .unwrap();
    let r = call(&app.router, request).await;
    let login = header(&r, "location");
    assert_eq!(login, "/login?next=%2Fcustomers%3Fq%3Da%2526b%26page%3D2");
    // With a session that expired while working, the page they were on.
    for (page, login) in [
        (
            "https://zingy.test/requests/7?a=b",
            "/login?next=%2Frequests%2F7%3Fa%3Db",
        ),
        ("https://zingy.test//evil.test", "/login"),
        ("https://zingy.test/", "/login"),
        ("nonsense", "/login"),
    ] {
        let request = form("POST", "/requests/7/comments")
            .header("hx-request", "true")
            .header("hx-current-url", page);
        let r = call(&app.router, request.body(Body::empty()).unwrap()).await;
        assert_eq!(header(&r, "hx-redirect"), login);
    }
    let html = text(
        call(
            &app.router,
            Request::get(&login).body(Body::empty()).unwrap(),
        )
        .await,
    )
    .await;
    assert!(html.contains("name=\"next\" value=\"/customers?q=a%26b&amp;page=2\""));
    let password = PASSWORD.replace(' ', "+");
    for (next, page) in [
        ("%2Frequests%2F1%3Fa%3Db", "/requests/1?a=b"),
        ("", "/"),
        ("https%3A%2F%2Fevil.test", "/"),
        ("%2F%2Fevil.test", "/"),
        ("%2F%5Cevil.test", "/"),
        ("%2F%09%2Fevil.test", "/"),
        ("javascript%3Aalert(1)", "/"),
    ] {
        let body = format!("email={EMAIL}&password={password}&next={next}");
        let r = call(
            &app.router,
            form("POST", "/login").body(body.into()).unwrap(),
        )
        .await;
        assert_eq!(header(&r, "hx-redirect"), page, "{next}");
    }
}

async fn outbox(db: &Database, port: u16) -> Outbox {
    let mailer = Mailer::new(&mail_settings(port)).unwrap();
    Outbox::new(db, mailer).await.unwrap()
}

async fn reminds_once_per_deadline(app: &App) {
    use crate::data::Status;
    let today = chrono::Local::now().date_naive();
    let day = |n| today + chrono::Days::new(n);
    let mut ids = Vec::new();
    for due in [Some(today), Some(day(1)), Some(day(2)), None] {
        let new = NewRequest {
            title: "Remind".into(),
            description: "x".into(),
            priority: Priority::Low,
            category_id: None,
            due,
        };
        ids.push(app.db.create_request(1, &new).await.unwrap());
    }
    let outbox = outbox(&app.db, 1).await;
    let take = async |by| {
        let mut found = Vec::new();
        let no_emails = |requests: &[WorkRequest]| {
            found.extend(requests.iter().map(|r| r.id));
            Vec::new()
        };
        app.db.remind(by, &outbox, no_emails).await.unwrap();
        found.retain(|id| ids.contains(id));
        found
    };
    assert_eq!(take(day(1)).await, ids[..2]);
    assert_eq!(take(day(1)).await, [0; 0]);
    // Another deadline, another reminder; and none once it is finished.
    let mut r = app.db.get_request(ids[0]).await.unwrap();
    r.due = Some(day(1));
    assert!(app.db.save_request(&r, 1, "x").await.unwrap());
    let mut r = app.db.get_request(ids[2]).await.unwrap();
    r.status = Status::Done;
    assert!(app.db.save_request(&r, 1, "x").await.unwrap());
    assert_eq!(take(day(2)).await, ids[..1]);

    // Each person decides whether they want emails.
    let choose = async |user: &User, cookie: &str, body: &str| {
        let r = submit(app, "POST", "/account/emails", cookie, body).await;
        assert_eq!(r.status(), StatusCode::OK);
        let emails = app.db.get_user(user.id).await.unwrap().emails;
        ([emails.changes, emails.new, emails.due], text(r).await)
    };
    let (user, cookie) = new_user(app, "emails.e@example.com", Role::Editor).await;
    let (emails, html) = choose(&user, &cookie, "email=new&email=changes").await;
    assert_eq!(emails, [true, true, false]);
    assert_eq!(html.matches(" checked").count(), 2);
    assert_eq!(choose(&user, &cookie, "").await.0, [false; 3]);
    assert_eq!(
        choose(&user, &cookie, "email=due").await.0,
        [false, false, true]
    );
    // The ones viewers don't get stay as they were, in case they handle requests some day.
    let (user, cookie) = new_user(app, "emails.v@example.com", Role::Viewer).await;
    let (emails, html) = choose(&user, &cookie, "").await;
    assert!(emails == [false, true, true] && !html.contains("New requests"));
}

async fn summarizes_and_exports_requests(app: &App) {
    let (_, viewer) = new_user(app, "viewer.s@example.com", Role::Viewer).await;
    let (editor, editing) = new_user(app, "editor.s@example.com", Role::Editor).await;
    let today = chrono::Local::now().date_naive();
    let mut ids = Vec::new();
    for (title, due) in [
        ("%3DQqa", today.to_string()),
        ("Qqb", String::new()),
        ("Qqc", String::new()),
    ] {
        let body = format!("title={title}&description=x&priority=low&due={due}");
        let r = submit(app, "POST", "/requests", &viewer, &body).await;
        ids.push(
            header(&r, "hx-redirect")
                .rsplit('/')
                .next()
                .unwrap()
                .parse::<i32>()
                .unwrap(),
        );
    }
    for (id, status) in [(ids[1], "in_progress"), (ids[2], "done")] {
        let body = format!(
            "status={status}&assigned_to={}&priority=low&version=1",
            editor.id
        );
        let r = submit(app, "PUT", &format!("/requests/{id}"), &editing, &body).await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let get = async |url: &str, cookie: &str| {
        let request = Request::get(url).header("cookie", cookie);
        call(&app.router, request.body(Body::empty()).unwrap()).await
    };
    for (view, expected) in [
        ("", &[0, 1, 2][..]),
        ("pending", &[0, 1]),
        ("unassigned", &[0]),
        ("soon", &[0]),
        ("mine", &[1]),
        ("done", &[2]),
    ] {
        let html = text(get(&format!("/requests?q=qq&view={view}"), &editing).await).await;
        let shown = |n: &usize| html.contains(&format!("\"/requests/{}\"", ids[*n]));
        assert_eq!((0..3).filter(shown).collect::<Vec<_>>(), expected, "{view}");
    }

    assert_eq!(
        get("/summary", &viewer).await.status(),
        StatusCode::FORBIDDEN
    );
    let html = text(get("/summary", &editing).await).await;
    assert!(html.contains("<strong>1</strong>Assigned to me"));
    // The load of each person says how much of it is already in progress.
    assert!(html.contains("<title>Someone, In progress: 1</title>"));
    let pending = crate::data::RequestFilter {
        pending: true,
        ..Default::default()
    };
    let pending = app.db.all_requests(&pending, 1000).await.unwrap();
    let open = |r: &&crate::data::WorkRequest| {
        r.assigned_to.is_none() && r.status == crate::data::Status::Open
    };
    let open = pending.iter().filter(open).count();
    assert!(open > 0 && html.contains(&format!("<title>Nobody, Open: {open}</title>")));
    // Each table adds up to the same.
    let pending = crate::data::RequestFilter {
        pending: true,
        ..Default::default()
    };
    let pending = app.db.all_requests(&pending, 1000).await.unwrap();
    let overdue = pending.iter().filter(|r| r.is_overdue(today)).count();
    let totals = format!(
        "<tfoot><tr><td>Total</td><td class=\"numeric\">{}</td><td class=\"numeric\">{overdue}</td></tr></tfoot>",
        pending.len()
    );
    assert_eq!(html.matches(&totals).count(), 3);
    // All of them were made just now.
    let all = crate::data::RequestFilter::default();
    let all = app.db.all_requests(&all, 1000).await.unwrap().len();
    let week = html.split("<li>").find(|li| li.contains(">This week<"));
    assert!(week.unwrap().contains(&format!(">{all}</text>")));
    let hours = html.split("class=\"unseen\">").skip(1);
    let hours = hours.filter_map(|cell| cell.split('<').next()?.parse::<usize>().ok());
    assert_eq!(hours.sum::<usize>(), all);
    let later = today + chrono::Days::new(2);
    assert!(app.db.requests_by_hour(later).await.unwrap().is_empty());

    // The file has what the list shows, and only what each person can see.
    let r = get("/requests/export?q=qq&view=pending", &viewer).await;
    let name = format!("attachment; filename=\"requests-{today}.xlsx\"");
    assert_eq!(header(&r, "content-disposition"), name);
    let file = to_bytes(r.into_body(), usize::MAX).await.unwrap();
    assert!(file.starts_with(b"PK") && file.len() > 5000);
    let (_, other) = new_user(app, "other.s@example.com", Role::Viewer).await;
    let empty = get("/requests/export?q=qq", &other).await.into_body();
    assert!(to_bytes(empty, usize::MAX).await.unwrap().len() < file.len());
}

async fn crosses_requests_by_category_and_priority(app: &App) {
    use crate::data::{NewRequest, Priority};
    app.db.create_category("<Crossed>").await.unwrap();
    let categories = app.db.list_categories().await.unwrap();
    let id = categories
        .iter()
        .find(|c| c.name == "<Crossed>")
        .unwrap()
        .id;
    for (title, priority, category_id) in [
        ("Crossed a", Priority::Urgent, Some(id)),
        ("Crossed b", Priority::Urgent, Some(id)),
        ("Crossed c", Priority::Low, Some(id)),
        ("Crossed d", Priority::Low, None),
    ] {
        let new = NewRequest {
            title: title.into(),
            description: "x".into(),
            priority,
            category_id,
            due: None,
        };
        app.db.create_request(1, &new).await.unwrap();
    }
    let get = async |url: &str| {
        let request = Request::get(url).header("cookie", &app.cookie);
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    let html = get("/summary").await;
    let table = html.split("aria-label=\"Pending requests by category and priority\"");
    let table = table.last().unwrap().split("</table>").next().unwrap();
    let row = table
        .split("<tr>")
        .find(|row| row.contains("&lt;Crossed&gt;</th>"));
    let row = row.unwrap();
    assert!(row.contains("&lt;Crossed&gt;, Urgent: 2\">2</a>"), "{row}");
    assert!(row.contains("&lt;Crossed&gt;, Low: 1\">1</a>"), "{row}");
    assert!(row.contains("total\">3</td>"), "{row}");
    // Without a category there is no list to go to.
    let none = table.split("<tr>").find(|row| row.contains(">None</th>"));
    assert!(!none.unwrap().contains("<a "));
    let pending = crate::data::RequestFilter {
        pending: true,
        ..Default::default()
    };
    let pending = app.db.all_requests(&pending, 1000).await.unwrap().len();
    assert!(table.contains(&format!(
        "<td class=\"numeric\">{pending}</td></tr></tfoot>"
    )));
    // Each number leads to those same requests.
    let link = row
        .split("href=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let list = get(&link.replace("&amp;", "&")).await;
    assert!(list.contains("Crossed a") && list.contains("Crossed b"));
    assert!(!list.contains("Crossed c") && !list.contains("Crossed d"));
}

async fn finds_what_each_one_can_see(app: &App) {
    let (_, mine) = new_user(app, "find.m@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "find.o@example.com", Role::Viewer).await;
    let body = "title=%3Cb%3EFindable&description=x&priority=low";
    let r = submit(app, "POST", "/requests", &mine, body).await;
    let url = header(&r, "hx-redirect").to_owned();
    let id = url.rsplit('/').next().unwrap();
    let link = format!("data-value=\"{url}\"");
    let find = async |cookie: &str, q: &str| {
        let request = Request::get(format!("/find?q={q}")).header("cookie", cookie);
        let r = call(&app.router, request.body(Body::empty()).unwrap()).await;
        assert_eq!(r.status(), StatusCode::OK, "{q}");
        text(r).await
    };
    for q in ["findable", id, &format!("%23{id}")] {
        for (cookie, times) in [(&mine, 1), (&other, 0), (&app.cookie, 1)] {
            let html = find(cookie, q).await;
            assert_eq!(html.matches(&link).count(), times, "{q}");
            assert!(!html.contains("<b>"));
        }
    }
    // Pages that would answer that they are forbidden aren't offered.
    assert!(find(&app.cookie, "ACTIV").await.contains("\"/activity\""));
    assert!(!find(&mine, "activ").await.contains("\"/activity\""));
    assert!(find(&mine, "+").await.contains("No matches"));
    find(&mine, "99999999999").await;
}

/// With a modal open, each label still leads to its own field.
async fn shows_a_calendar(app: &App) {
    let (_, mine) = new_user(app, "cal.m@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "cal.o@example.com", Role::Viewer).await;
    for (title, due) in [
        ("Cal+first", "2091-02-01"),
        ("Cal+last", "2091-02-28"),
        ("Cal+next", "2091-03-01"),
    ] {
        let body = format!("title={title}&description=x&priority=urgent&due={due}");
        let r = submit(app, "POST", "/requests", &mine, &body).await;
        assert_eq!(r.status(), StatusCode::OK);
    }
    let month = async |month: &str, cookie: &str| {
        let url = format!("/requests/calendar?month={month}");
        let request = Request::get(url).header("cookie", cookie);
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    let html = month("2091-02", &mine).await;
    assert!(html.contains("Cal first") && html.contains("Cal last") && !html.contains("Cal next"));
    assert!(html.contains("month=2091-01") && html.contains("month=2091-03"));
    assert!(!month("2091-02", &other).await.contains("Cal first"));
    let now = chrono::Local::now().format("%Y").to_string();
    for wrong in ["", "nonsense", "2091-13", "99999-01", "-1-01"] {
        assert!(
            month(wrong, &mine).await.contains(&format!(" {now}</h2>")),
            "{wrong}"
        );
    }
}

async fn moves_requests_on_the_board(app: &App) {
    let (_, viewer) = new_user(app, "board.v@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "board.o@example.com", Role::Viewer).await;
    let (me, editor) = new_user(app, "board.e@example.com", Role::Editor).await;
    let body = "title=On+the+board&description=x&priority=urgent";
    let r = submit(app, "POST", "/requests", &viewer, body).await;
    let id = header(&r, "hx-redirect").replace("/requests/", "");
    let board = async |cookie: &str| {
        let request = Request::get("/requests/board").header("cookie", cookie);
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    let html = board(&viewer).await;
    assert!(html.contains("On the board") && !html.contains("hx-put"));
    assert!(!board(&other).await.contains("On the board"));
    let html = board(&editor).await;
    let start = html
        .find(&format!("/requests/{id}/status/done?version="))
        .unwrap();
    let url = html[start..].split('"').next().unwrap();
    let mine = async |cookie: &str| {
        let request = Request::get("/requests/board?mine=true").header("cookie", cookie);
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    assert!(!mine(&editor).await.contains("On the board"));
    // It means nothing for those who don't handle requests.
    assert!(mine(&viewer).await.contains("On the board"));

    let r = submit(app, "PUT", url, &viewer, "").await;
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
    let r = submit(app, "PUT", url, &editor, "").await;
    let moved = header(&r, "hx-trigger");
    assert!(
        moved.contains("requests-changed") && moved.contains("success"),
        "{moved}"
    );
    let status = async || {
        let id = id.parse().unwrap();
        app.db.get_request(id).await.unwrap().status
    };
    assert_eq!(status().await, crate::data::Status::Done);
    // The same page, which doesn't know about it.
    let r = submit(app, "PUT", &url.replace("done", "rejected"), &editor, "").await;
    assert!(header(&r, "hx-trigger").contains("Someone else changed"));
    assert_eq!(status().await, crate::data::Status::Done);
    let r = submit(app, "PUT", &url.replace("done", "nonsense"), &editor, "").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);

    let version = app
        .db
        .get_request(id.parse().unwrap())
        .await
        .unwrap()
        .version;
    let body = format!(
        "status=done&priority=low&assigned_to={}&version={version}",
        me.id
    );
    let r = submit(app, "PUT", &format!("/requests/{id}"), &editor, &body).await;
    assert_eq!(r.status(), StatusCode::OK);
    assert!(mine(&editor).await.contains("On the board"));
    // It keeps showing the same when it reloads.
    assert!(
        mine(&editor)
            .await
            .contains("hx-get=\"/requests/board?mine=true\"")
    );
}

async fn tells_other_people_what_changed(app: &App) {
    let (_, viewer) = new_user(app, "live@example.com", Role::Viewer).await;
    assert_eq!(visit(app, "/live", "").await, StatusCode::SEE_OTHER);
    let request = Request::get("/live").header("cookie", &viewer);
    let r = call(&app.router, request.body(Body::empty()).unwrap()).await;
    assert_eq!(header(&r, "content-type"), "text/event-stream");
    let r = submit(
        app,
        "POST",
        "/requests",
        &viewer,
        "title=Live&description=x&priority=low",
    )
    .await;
    let announced = header(&r, "zingy-announced");
    assert!(announced.contains("request-changed=") && announced.contains(" requests-changed="));
    // What fails changes nothing.
    let r = submit(app, "POST", "/requests", &viewer, "title=").await;
    assert_eq!(header(&r, "zingy-announced"), "");
}

async fn keeps_field_ids_unique(app: &App) {
    app.db.create_category("Unique").await.unwrap();
    let body = "title=Ids&description=x&priority=low";
    let r = submit(app, "POST", "/requests", &app.cookie, body).await;
    let url = header(&r, "hx-redirect");
    let mut ids = Vec::new();
    for url in [&url, &format!("{url}/edit")] {
        let (status, html) = view(app, url).await;
        assert_eq!(status, StatusCode::OK);
        let found = html.split(" id=\"").skip(1);
        ids.extend(found.map(|rest| rest.split('"').next().unwrap().to_owned()));
        for label in html.split("<label for=\"").skip(1) {
            let label = label.split('"').next().unwrap();
            assert!(html.contains(&format!("id=\"{label}\"")), "{label}");
        }
    }
    let count = ids.len();
    ids.sort();
    ids.dedup();
    assert!(count > 10 && ids.len() == count);
}

async fn follows_requests(app: &App) {
    let (ana, ana_cookie) = new_user(app, "ana.r@example.com", Role::Viewer).await;
    let (_, other) = new_user(app, "other.r@example.com", Role::Viewer).await;
    let (editor, editor_cookie) = new_user(app, "editor.r@example.com", Role::Editor).await;
    let page = async |url: &str, cookie: &str| {
        let request = Request::get(url)
            .header("cookie", cookie)
            .body(Body::empty());
        text(call(&app.router, request.unwrap()).await).await
    };

    let r = submit(
        app,
        "POST",
        "/requests",
        &ana_cookie,
        "title=+&description=",
    )
    .await;
    assert_eq!(r.status(), StatusCode::UNPROCESSABLE_ENTITY);
    let body = "priority=normal&title=New+%3Cb%3Elaptop&description=100%25+needed%0D%0ASoon";
    let r = submit(app, "POST", "/requests", &ana_cookie, body).await;
    let url = header(&r, "hx-redirect");
    let id: i32 = url.strip_prefix("/requests/").unwrap().parse().unwrap();
    let request = app.db.get_request(id).await.unwrap();
    assert_eq!(
        (request.created_by, request.description.as_str()),
        (ana.id, "100% needed\nSoon")
    );
    assert!(request.created_at.len() == 20 && request.created_at.ends_with('Z'));

    // Hers and whoever handles them: for others, it doesn't exist.
    let html = page(&url, &ana_cookie).await;
    assert!(html.contains("New &lt;b&gt;laptop") && !html.contains("name=\"status\""));
    assert!(page(&url, &editor_cookie).await.contains("name=\"status\""));
    assert_eq!(visit(app, &url, &other).await, StatusCode::NOT_FOUND);
    let comments = format!("{url}/comments");
    let r = submit(app, "POST", &comments, &other, "comment=Hi").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
    for (query, cookie, listed) in [
        ("", &ana_cookie, true),
        ("", &other, false),
        ("", &editor_cookie, true),
        ("?q=100%25", &editor_cookie, true),
        ("?q=100_", &editor_cookie, false),
        ("?view=open", &editor_cookie, true),
        ("?view=done", &editor_cookie, false),
        ("?view=mine", &editor_cookie, false),
    ] {
        let html = page(&format!("/requests{query}"), cookie).await;
        assert_eq!(html.contains("laptop"), listed, "{query}");
    }

    // Only editors handle them, and only editors can have them assigned.
    let handle = async |cookie: &str, status: &str, assigned: i32, version: i32| {
        let body =
            format!("status={status}&assigned_to={assigned}&version={version}&priority=normal");
        submit(app, "PUT", &url, cookie, &body).await.status()
    };
    let (ok, invalid) = (StatusCode::OK, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        handle(&ana_cookie, "done", editor.id, 1).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(handle(&editor_cookie, "done", ana.id, 1).await, invalid);
    assert_eq!(handle(&editor_cookie, "lost", editor.id, 1).await, invalid);
    let (one, two) = tokio::join!(
        handle(&editor_cookie, "in_progress", editor.id, 1),
        handle(&app.cookie, "in_progress", editor.id, 1)
    );
    assert!([(ok, invalid), (invalid, ok)].contains(&(one, two)));
    assert!(
        page("/requests?view=mine", &editor_cookie)
            .await
            .contains("laptop")
    );

    let r = submit(app, "POST", &comments, &ana_cookie, "comment=+").await;
    assert_eq!(r.status(), invalid);
    let r = submit(
        app,
        "POST",
        &comments,
        &ana_cookie,
        "comment=Any+%3Ci%3Enews",
    )
    .await;
    assert_eq!(header(&r, "hx-trigger"), r#"{"request-changed":true}"#);
    let html = page(&url, &ana_cookie).await;
    let (others, hers) = html.split_once("class=\"mine\"").expect("one is hers");
    assert!(others.contains("Status: Open → In progress"));
    assert!(hers.contains("(you)") && hers.contains("Any &lt;i&gt;news"));
    // Of the two who tried to handle it, only one did.
    let seen = page(&url, &editor_cookie).await + &page(&url, &app.cookie).await;
    assert_eq!(seen.matches("(you)").count(), 1);
    assert_eq!(seen.matches("Any &lt;i&gt;news").count(), 2);
    let entries = app.db.request_entries(id).await.unwrap();
    let texts: Vec<_> = entries
        .iter()
        .map(|e| (e.comment, e.text.as_str()))
        .collect();
    let change = "Status: Open → In progress. Assigned to: Someone";
    assert_eq!(texts, [(false, change), (true, "Any <i>news")]);

    // It can go back to nobody, and saving without changes adds nothing.
    let body = "status=in_progress&assigned_to=&priority=normal&version=2";
    for body in [
        body,
        "status=in_progress&assigned_to=&priority=normal&version=3",
    ] {
        assert_eq!(
            submit(app, "PUT", &url, &editor_cookie, body)
                .await
                .status(),
            ok
        );
    }
    let request = app.db.get_request(id).await.unwrap();
    assert_eq!((request.assigned_to, request.version), (None, 3));
    assert_eq!(app.db.request_entries(id).await.unwrap().len(), 3);
}

/// Saves a user as their form does, with what they have now.
async fn save_user(app: &App, user: &User, cookie: &str, body: &str) -> Response {
    let (email, version) = (&user.email, app.db.get_user(user.id).await.unwrap().version);
    let body = format!("{body}&email={email}&version={version}");
    submit(app, "PUT", &format!("/users/{}", user.id), cookie, &body).await
}

/// Two administrators with the same user open don't undo what the other does.
async fn notices_simultaneous_user_edits(app: &App) {
    let (user, cookie) = new_user(app, "edited.u@example.com", Role::Editor).await;
    let some = Emails {
        new: false,
        ..Emails::ALL
    };
    app.db.set_emails(user.id, some).await.unwrap();
    let url = format!("/users/{}", user.id);
    let save = async |body: &str| {
        let r = submit(app, "PUT", &url, &app.cookie, body).await;
        (r.status(), text(r).await)
    };
    let (ok, invalid) = (StatusCode::OK, StatusCode::UNPROCESSABLE_ENTITY);
    let deactivate = "name=Eva&email=edited.u@example.com&role=viewer&version=1";
    assert_eq!(save(deactivate).await.0, ok);
    let late = "name=Late&email=edited.u@example.com&role=admin&active=true&version=1";
    let (status, html) = save(late).await;
    assert!(status == invalid && html.contains("nothing of yours was saved"));
    assert!(html.contains("value=\"Eva\"") && html.contains("name=\"version\" value=\"2\""));
    let now = app.db.get_user(user.id).await.unwrap();
    assert_eq!(
        (now.active, now.role, now.emails),
        (false, Role::Viewer, some)
    );
    let (_, list) = view(app, "/users").await;
    let mut rows = list.split("<tr").filter(|r| r.contains("person"));
    let row = rows.find(|r| r.contains("<td>edited.u@example.com</td>"));
    let row = row.expect("they are in the list");
    assert!(row.contains(">Eva<") && row.contains(">Inactive<"));

    // A wrong email can be corrected, but not to someone else's.
    let body = |email: &str| format!("name=Eva&email={email}&role=viewer&active=true&version=2");
    let (status, html) = save(&body("TEST@example.com")).await;
    assert!(status == invalid && html.contains("already a user with this email"));
    assert_eq!(save(&body("nonsense")).await.0, invalid);
    assert_eq!(save(&body("right.u@example.com")).await.0, ok);
    // Being active again doesn't bring back the sessions from before.
    assert_eq!(
        visit(app, "/customers", &cookie).await,
        StatusCode::SEE_OTHER
    );
    assert!(
        sign_in(app, "edited.u@example.com", "only+for+tests")
            .await
            .is_none()
    );
    assert!(
        sign_in(app, "right.u@example.com", "only+for+tests")
            .await
            .is_some()
    );
    assert_eq!(
        submit(app, "PUT", "/users/999999", &app.cookie, "")
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

async fn records_activity(app: &App) {
    let me = &app.cookie;
    let (_, editor) = new_user(app, "act.e@example.com", Role::Editor).await;
    let latest = async |q: &str| {
        let (status, html) = view(app, &format!("/activity?q={q}")).await;
        assert_eq!(status, StatusCode::OK);
        html
    };
    let ok = async |method, url: &str, cookie: &str, body| {
        let r = submit(app, method, url, cookie, body).await;
        assert_eq!(r.status(), StatusCode::OK, "{method} {url}");
        r
    };
    let body = "name=%3Ci%3EActive+Co&email=a%40example.com&active=true";
    ok("POST", "/customers", &editor, body).await;
    assert!(
        latest("Active+Co")
            .await
            .contains("Added the customer &lt;i&gt;Active Co")
    );

    let today = chrono::Local::now().date_naive();
    let tomorrow = today + chrono::Days::new(1);
    for (days, found) in [
        (format!("from={today}&to={today}"), true),
        (format!("from={tomorrow}"), false),
        (format!("to={}", today - chrono::Days::new(1)), false),
        // Someone can write anything in the address.
        ("from=x&to=9999-12-31".into(), true),
    ] {
        let html = latest(&format!("Active+Co&{days}")).await;
        assert_eq!(html.contains("Added the customer"), found, "{days}");
    }

    // Only what changed, and without the email.
    let (user, _) = new_user(app, "act.v@example.com", Role::Viewer).await;
    let (url, name) = (format!("/users/{}", user.id), &user.name);
    let body = format!(
        "version={}&name={name}&email=act.w%40example.com&role=editor",
        user.version
    );
    ok("PUT", &url, me, &body).await;
    let expected =
        format!("Edited the user {name}: another email, from Viewer to Editor, can&#39;t");
    let html = latest("another+email").await;
    assert!(html.replace("can't", "can&#39;t").contains(&expected) && !html.contains("act.w"));
    let same = format!(
        "version={}&name={name}&email=act.w%40example.com&role=editor",
        user.version + 1
    );
    ok("PUT", &url, me, &same).await;
    assert_eq!(
        latest("another+email")
            .await
            .matches("Edited the user")
            .count(),
        1
    );

    // Its own history goes away with it.
    let r = ok(
        "POST",
        "/requests",
        &editor,
        "title=Act+gone&description=x&priority=low",
    )
    .await;
    ok("DELETE", &header(&r, "hx-redirect"), &editor, "").await;
    assert!(latest("Act+gone").await.contains("Deleted the request #"));

    // What fails isn't there, and only administrators see it.
    submit(app, "POST", "/customers", &editor, "name=Never+Co&email=x").await;
    assert!(latest("Never+Co").await.contains("Nothing to show"));
    assert!(latest("%25").await.contains("Nothing to show"));
    assert_eq!(
        visit(app, "/activity", &editor).await,
        StatusCode::FORBIDDEN
    );
}

async fn keeps_an_administrator(app: &App) {
    let (me, _) = app.db.find_login(EMAIL).await.unwrap().unwrap();
    for body in ["name=Test&role=viewer&active=true", "name=Test&role=admin"] {
        let r = save_user(app, &me, &app.cookie, body).await;
        assert!(text(r).await.contains("at least one active administrator"));
    }

    // With another one, both can't remove each other at the same time.
    let (other, cookie) = new_user(app, "other@example.com", Role::Admin).await;
    let demote = "name=Demoted&role=viewer&active=true";
    let url = format!("/users/{}", other.id);
    tokio::join!(
        save_user(app, &me, &cookie, demote),
        save_user(app, &other, &app.cookie, demote)
    );
    let users = app.db.list_users().await.unwrap();
    assert!(users.iter().any(|u| u.role == Role::Admin && u.active));
    let version = app.db.get_user(me.id).await.unwrap().version;
    let me = User {
        role: Role::Admin,
        version,
        ..me
    };
    assert_eq!(app.db.update_user(&me).await.unwrap(), UserSaved::Yes);

    // Deactivating someone closes their session and doesn't let them back in.
    let r = save_user(app, &other, &app.cookie, "name=Other&role=admin").await;
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(
        visit(app, "/customers", &cookie).await,
        StatusCode::SEE_OTHER
    );
    assert!(
        sign_in(app, "other@example.com", "only+for+tests")
            .await
            .is_none()
    );
    let r = submit(app, "POST", &format!("{url}/link"), &app.cookie, "").await;
    assert_eq!(r.status(), StatusCode::NOT_FOUND);
}

/// Every request is logged with whoever made it.
async fn identifies_who_acts(app: &App) {
    let (user, cookie) = new_user(app, "acts@example.com", Role::Viewer).await;
    let actor = |r: &Response| r.extensions().get::<zingy::Actor>().map(|a| a.0.clone());
    let expected = Some(format!("user:{}", user.id));
    // Also when it is forbidden.
    let r = submit(app, "DELETE", "/customers/2", &cookie, "").await;
    assert_eq!(
        (r.status(), actor(&r)),
        (StatusCode::FORBIDDEN, expected.clone())
    );
    let body = "email=acts@example.com&password=only+for+tests";
    assert_eq!(
        actor(&submit(app, "POST", "/login", "", body).await),
        expected
    );
    assert_eq!(
        actor(&submit(app, "POST", "/login", "", "email=x&password=x").await),
        None
    );
}

async fn changes_own_password(app: &App) {
    let email = "changes@example.com";
    let (_, here) = new_user(app, email, Role::Viewer).await;
    let elsewhere = sign_in(app, email, "only+for+tests").await.unwrap();
    let change = async |current: &str| {
        let body = format!("current={current}&password=a+new+password&repeat=a+new+password");
        submit(app, "POST", "/account", &here, &body).await
    };
    assert!(
        text(change("wrong").await)
            .await
            .contains("not your current password")
    );
    assert_eq!(change("only+for+tests").await.status(), StatusCode::OK);
    let request = Request::get("/account").header("cookie", &here);
    let html = text(call(&app.router, request.body(Body::empty()).unwrap()).await).await;
    // How hard to guess the new one is, taking into account the email, which is there.
    assert!(html.contains("data-field=\"password\" data-avoid=\"name email current\""));
    assert!(html.contains(&format!("name=\"email\" value=\"{email}\"")));
    assert_eq!(
        visit(app, "/account", &elsewhere).await,
        StatusCode::SEE_OTHER
    );
    assert!(sign_in(app, email, "only+for+tests").await.is_none());
    assert!(sign_in(app, email, "a+new+password").await.is_some());
}

async fn closes_other_sessions(app: &App) {
    let email = "sessions@example.com";
    let (_, here) = new_user(app, email, Role::Viewer).await;
    let page = async || {
        let request = Request::get("/account").header("cookie", &here);
        text(call(&app.router, request.body(Body::empty()).unwrap()).await).await
    };
    assert!(page().await.contains("anywhere else"));
    let first = sign_in(app, email, "only+for+tests").await.unwrap();
    assert!(page().await.contains("another session open"));
    let second = sign_in(app, email, "only+for+tests").await.unwrap();
    assert!(page().await.contains("2 other sessions"));
    let r = submit(app, "POST", "/account/sessions", &here, "").await;
    assert_eq!(r.status(), StatusCode::OK);
    for (session, expected) in [
        (&here, StatusCode::OK),
        (&first, StatusCode::SEE_OTHER),
        (&second, StatusCode::SEE_OTHER),
        // Nobody else's.
        (&app.cookie, StatusCode::OK),
    ] {
        assert_eq!(visit(app, "/account", session).await, expected);
    }
    assert!(page().await.contains("anywhere else"));
}

/// What someone does in one copy of the application is known in the others.
async fn agrees_with_another_copy(app: &App) {
    let other = router(&app.db);
    let email = "copies@example.com";
    let (_, cookie) = new_user(app, email, Role::Viewer).await;

    // The page that listens in one hears what is changed in the other.
    let listen = Request::get("/live").header("cookie", &cookie);
    let heard = call(&other, listen.body(Body::empty()).unwrap()).await;
    let mut heard = heard.into_body().into_data_stream();
    let body = "title=Copies&description=x&priority=low";
    let made = submit(app, "POST", "/requests", &cookie, body).await;
    let announced = header(&made, "zingy-announced");
    let number = announced
        .split(' ')
        .find_map(|event| event.strip_prefix("requests-changed="))
        .unwrap();
    let wanted = format!("\"requests-changed\":{number}");
    let hears = async {
        while let Some(event) = heard.next().await {
            if String::from_utf8_lossy(&event.unwrap()).contains(&wanted) {
                return;
            }
        }
        panic!("it was closed");
    };
    let hears = tokio::time::timeout(Duration::from_secs(10), hears);
    hears.await.expect("the other copy doesn't know");

    // Half of the attempts in each one.
    let enter = async |router: &Router, password: &str| {
        let body = format!("email={email}&password={password}");
        let request = form("POST", "/login").body(body.into()).unwrap();
        call(router, request).await.status()
    };
    for router in [&app.router, &other] {
        for _ in 0..5 {
            let status = enter(router, "wrong").await;
            assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        }
    }
    let password = PASSWORD.replace(' ', "+");
    for router in [&app.router, &other] {
        let status = enter(router, &password).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    }
}

/// Needs a database without users.
async fn creates_the_first_account(db: &Database) {
    prepare(db).await;
    // Not the copy that made the link.
    let digest = zingy::auth::digest(SETUP);
    let link = db.create_setup_link(&digest, SESSION).await;
    link.unwrap();
    let old = zingy::auth::digest("old");
    let link = db.create_setup_link(&old, Duration::ZERO).await;
    link.unwrap();
    let router = router(db);
    let get =
        async |url: String| call(&router, Request::get(url).body(Body::empty()).unwrap()).await;
    let create = async |token: &str, password: &str, repeat: &str| {
        let body =
            format!("token={token}&name=Ana&email={EMAIL}&password={password}&repeat={repeat}");
        call(&router, form("POST", "/setup").body(body.into()).unwrap()).await
    };
    let password = PASSWORD.replace(' ', "+");
    assert!(
        text(get("/login".into()).await)
            .await
            .contains("no accounts yet")
    );
    assert_eq!(get("/setup".into()).await.status(), StatusCode::NOT_FOUND);
    for wrong in ["guess", "old"] {
        assert_eq!(
            create(wrong, &password, &password).await.status(),
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        get(format!("/setup?token={SETUP}")).await.status(),
        StatusCode::OK
    );
    let html = text(create(SETUP, "short", "different").await).await;
    assert!(
        html.contains("between 12 and 128")
            && html.contains("don't match")
            && !html.contains("value=\"short\"")
    );
    assert!(!db.has_users().await.unwrap());

    // Two at once: only one can be the first.
    let (a, b) = tokio::join!(
        create(SETUP, &password, &password),
        create(SETUP, &password, &password)
    );
    let mut statuses = [a.status().as_u16(), b.status().as_u16()];
    statuses.sort();
    assert_eq!(statuses, [200, 404]);
    assert_eq!(
        get(format!("/setup?token={SETUP}")).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn first_account_in_memory() {
    creates_the_first_account(&Database::in_memory()).await;
}

/// Runs each check as its own test, with the data in memory.
macro_rules! in_memory {
    ($($check:ident),* $(,)?) => {
        mod in_memory {
            $(#[tokio::test]
            async fn $check() {
                super::$check(&super::app(super::Database::in_memory()).await).await;
            })*
        }
    };
}

in_memory!(
    whole_page_or_fragment,
    sorts_customers,
    sorts_requests_and_users,
    changes_tabs_without_the_page,
    offers_shortcuts_in_the_list,
    searches_and_paginates,
    creates_edits_and_deletes,
    deletes_several_customers,
    imports_customers,
    notices_simultaneous_edits,
    returns_form_errors,
    rejects_cross_site_requests,
    serves_assets_and_components,
    chooses_from_a_list,
    answers_the_notices,
    saves_tasks,
    counts_votes,
    receives_a_form_in_steps,
    edits_many_rows,
    filters_from_the_side,
    treats_special_characters_as_text,
    requires_signing_in,
    signs_in_and_out,
    limits_sign_in_attempts,
    invites_users,
    respects_roles,
    records_activity,
    finds_what_each_one_can_see,
    keeps_an_administrator,
    changes_own_password,
    closes_other_sessions,
    identifies_who_acts,
    organizes_requests,
    corrects_and_deletes_requests,
    attaches_files,
    shows_pictures,
    lists_files,
    returns_after_signing_in,
    notices_simultaneous_user_edits,
    keeps_field_ids_unique,
    tells_other_people_what_changed,
    shows_a_calendar,
    moves_requests_on_the_board,
    reminds_once_per_deadline,
    summarizes_and_exports_requests,
    crosses_requests_by_category_and_priority,
    agrees_with_other_databases,
    keeps_what_it_is_given,
    does_the_same_thing_once,
    follows_requests,
);

/// Nobody notices that the server closed the connections that were waiting.
async fn recovers_from_lost_connections(app: &App, settings: &Settings) {
    let ten = async || {
        let visits = (0..10).map(|_| {
            let (router, cookie) = (app.router.clone(), app.cookie.clone());
            let request = Request::get("/customers")
                .header("cookie", cookie)
                .body(Body::empty());
            tokio::spawn(async move { call(&router, request.unwrap()).await.status() })
        });
        for visit in visits.collect::<Vec<_>>() {
            assert_eq!(visit.await.unwrap(), StatusCode::OK);
        }
    };
    ten().await;
    Database::cut_connections(settings).await.unwrap();
    ten().await;

    // Nor that another query got stuck, even if it happens to every connection.
    let stuck = (0..10).map(|_| {
        let db = app.db.clone();
        tokio::spawn(async move { matches!(db.slow_query().await, Err(WebError::Busy(_))) })
    });
    for query in stuck.collect::<Vec<_>>() {
        assert!(query.await.unwrap());
    }
    ten().await;
}

/// What each database does in its own way.
async fn agrees_with_other_databases(app: &App) {
    let (db, order) = (&app.db, CustomerOrder::default());
    let (name, email) = ("Íñigo Ñandú", "ÍÑIGO@example.com");
    db.create_customer(name, email, true).await.unwrap();
    for (text, found) in [("íñigo", 1), ("ÑANDÚ", 1), ("inigo", 0)] {
        let page = db.search_customers(text, order, 1).await.unwrap();
        assert_eq!(page.rows.len(), found, "{text}");
    }
    // The same email in another case, also with accents, is the same person.
    let again = [("Other".to_owned(), "íñigo@example.com".to_owned())];
    assert_eq!(db.import_customers(&again).await.unwrap(), 0);
    let viewer = Role::Viewer;
    assert!(
        db.create_user("One", email, viewer)
            .await
            .unwrap()
            .is_some()
    );
    let taken = db.create_user("Two", "íñigo@example.com", viewer).await;
    assert!(taken.unwrap().is_none());
    assert!(db.create_category("Ñuñoa").await.unwrap());
    assert!(!db.create_category("ñUÑOA").await.unwrap());

    // PostgreSQL can't keep this character.
    db.create_customer("Nul\0l", "nul@example.com", true)
        .await
        .unwrap();
    db.search_customers("a\0b", order, 1).await.unwrap();

    // Whoever comments either arrives before or finds out that it's gone.
    let user = db.list_users().await.unwrap()[0].id;
    for _ in 0..10 {
        let new = NewRequest {
            title: "Race".into(),
            description: "x".into(),
            priority: Priority::Normal,
            category_id: None,
            due: None,
        };
        let id = db.create_request(user, &new).await.unwrap();
        let (gone, comment) = tokio::join!(
            db.delete_request(id, false),
            db.comment_request(id, user, "Hi")
        );
        assert!(gone.unwrap());
        assert!(matches!(comment, Ok(()) | Err(WebError::NotFound)));
        assert!(db.request_entries(id).await.unwrap().is_empty());
    }
}

/// Texts as long as they can be, moments and files, the same in every database.
async fn keeps_what_it_is_given(app: &App) {
    let (db, order) = (&app.db, CustomerOrder::default());
    // An emoji is one character, and not the same as any other.
    let name = "🍕".repeat(80);
    db.create_customer(&name, "emoji@example.com", true)
        .await
        .unwrap();
    for (text, found) in [("🍕🍕", 1), ("🍺", 0)] {
        let page = db.search_customers(text, order, 1).await.unwrap();
        assert_eq!(page.rows.len(), found, "{text}");
    }
    let page = db.search_customers("emoji@", order, 1).await.unwrap();
    assert_eq!(page.rows[0].name, name);
    assert!(db.create_category(&"🍕".repeat(50)).await.unwrap());

    // Saving the same again is not the same as not finding it.
    let user = db.find_login(EMAIL).await.unwrap().unwrap().0;
    for _ in 0..2 {
        db.set_emails(user.id, Emails::ALL).await.unwrap();
    }
    let missing = db.set_emails(-1, Emails::ALL).await;
    assert!(matches!(missing, Err(WebError::NotFound)));

    let new = NewRequest {
        title: "🍕".repeat(120),
        description: "🍕".repeat(2000),
        priority: Priority::Normal,
        category_id: None,
        due: None,
    };
    let id = db.create_request(user.id, &new).await.unwrap();
    let request = db.get_request(id).await.unwrap();
    assert_eq!(request.title, new.title);
    assert_eq!(request.description, new.description);
    db.comment_request(id, user.id, &new.description)
        .await
        .unwrap();
    // In UTC, whatever the time zone of the server is.
    let now = chrono::Utc::now();
    let entries = db.request_entries(id).await.unwrap();
    for text in [&request.created_at, &entries[0].created_at] {
        let time: chrono::DateTime<chrono::Utc> = text.parse().unwrap();
        assert!((now - time).num_seconds().abs() < 60, "{text}");
    }
    let hours = db.requests_by_hour(now.date_naive()).await.unwrap();
    let hour = request.created_at[..13].to_owned();
    assert!(
        hours
            .iter()
            .any(|(h, _)| h.format("%FT%H").to_string() == hour)
    );

    // The largest file, with every byte.
    let content: Vec<u8> = (0..10 * 1024 * 1024).map(|i| i as u8).collect();
    let file = NewAttachment {
        request_id: id,
        user_id: user.id,
        name: "🍕".repeat(200),
        content: content.clone(),
    };
    assert!(db.add_attachment(file).await.unwrap());
    let files = db.list_attachments(id).await.unwrap();
    let (name, kept) = db.get_attachment(id, files[0].id).await.unwrap();
    assert_eq!(name, "🍕".repeat(200));
    assert!(kept == content);
    assert!(db.delete_request(id, false).await.unwrap());
}

/// Several people doing the same at the same time: only what fits is done.
async fn does_the_same_thing_once(app: &App) {
    let me = app.db.find_login(EMAIL).await.unwrap().unwrap().0.id;
    let new = NewRequest {
        title: "At once".into(),
        description: "x".into(),
        priority: Priority::Normal,
        category_id: None,
        due: None,
    };
    let id = app.db.create_request(me, &new).await.unwrap();
    let request = app.db.get_request(id).await.unwrap();
    let customers: Vec<_> = (0..200)
        .map(|i| (format!("Once {i}"), format!("once{i}@example.com")))
        .collect();
    let all = (0..8).map(|i| {
        let (db, request, customers) = (app.db.clone(), request.clone(), customers.clone());
        tokio::spawn(async move {
            let user = db.create_user("Once", "once@example.com", Role::Viewer);
            let user = user.await.unwrap().is_some();
            let category = db.create_category("At once").await.unwrap();
            let imported = db.import_customers(&customers).await.unwrap();
            let saved = db.save_request(&request, me, "Changed").await.unwrap();
            let file = NewAttachment {
                request_id: id,
                user_id: me,
                name: format!("{i}.txt"),
                content: vec![0],
            };
            assert!(db.add_attachment(file).await.unwrap());
            (user, category, imported, saved)
        })
    });
    let (mut users, mut categories, mut imported, mut saved) = (0, 0, 0, 0);
    for one in all.collect::<Vec<_>>() {
        let (user, category, customers, request) = one.await.unwrap();
        users += usize::from(user);
        categories += usize::from(category);
        imported += customers;
        saved += usize::from(request);
    }
    assert_eq!((users, categories, imported, saved), (1, 1, 200, 1));
    let entries = app.db.request_entries(id).await.unwrap();
    assert_eq!(entries.iter().filter(|e| e.text == "Changed").count(), 1);

    // Up to the most files that a request can have.
    let more = (0..20).map(|i| {
        let db = app.db.clone();
        tokio::spawn(async move {
            let file = NewAttachment {
                request_id: id,
                user_id: me,
                name: format!("more{i}.txt"),
                content: vec![0],
            };
            db.add_attachment(file).await.unwrap()
        })
    });
    let mut added = 0;
    for one in more.collect::<Vec<_>>() {
        added += usize::from(one.await.unwrap());
    }
    assert_eq!(added, MAX_ATTACHMENTS - 8);

    // And only one deletes each file.
    let files = app.db.list_attachments(id).await.unwrap();
    let (a, b) = tokio::join!(
        app.db.delete_attachment(id, files[0].id, me),
        app.db.delete_attachment(id, files[0].id, me)
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert!(app.db.delete_request(id, false).await.unwrap());
}

/// The ones that were waiting when the application closed are sent when it starts again.
async fn keeps_emails_after_a_restart(app: &App, settings: &Settings) {
    let (port, emails) = mail_server(false);
    let emails = std::sync::Arc::new(std::sync::Mutex::new(emails));
    // Without blocking whoever sends them.
    let received = async || {
        let emails = emails.clone();
        let wait = move || emails.lock().unwrap().recv_timeout(Duration::from_secs(15));
        tokio::task::spawn_blocking(wait).await.unwrap().unwrap()
    };
    let today = chrono::Local::now().date_naive();
    let new = NewRequest {
        title: "Restart".into(),
        description: "x".into(),
        priority: Priority::Low,
        category_id: None,
        due: Some(today),
    };
    let id = app.db.create_request(1, &new).await.unwrap();
    let found = |requests: &[WorkRequest]| {
        assert!(requests.iter().any(|r| r.id == id));
        vec![Email::new("due@example.com", "Due", "x")]
    };

    // It closes before sending them.
    let closed = outbox(&app.db, port).await;
    let first = Email::new("first@example.com", "First", "x");
    closed.add(first).await.unwrap();
    // If the reminder can't be added, it isn't lost.
    let broken = Outbox::Kept(Jobs::new(app.db.for_zingy().unwrap()));
    assert!(app.db.remind(today, &broken, found).await.is_err());
    app.db.remind(today, &closed, found).await.unwrap();
    let none = |requests: &[WorkRequest]| {
        assert!(requests.is_empty());
        Vec::new()
    };
    app.db.remind(today, &closed, none).await.unwrap();
    drop(closed);
    assert!(emails.lock().unwrap().try_recv().is_err());

    let again = Database::connect(settings).await.unwrap();
    let sending = outbox(&again, port).await.start();
    let both = received().await + &received().await;
    assert!(both.contains("RCPT TO:<first@") && both.contains("RCPT TO:<due@"));
    sending.stop().await;
    // Nor are they sent again.
    let sending = outbox(&again, port).await.start();
    tokio::time::sleep(Duration::from_secs(1)).await;
    sending.stop().await;
    assert!(emails.lock().unwrap().try_recv().is_err());
}

/// Two changes that wait for each other both end up done.
async fn survives_deadlocks(app: &App) {
    let (one, _) = new_user(app, "lock1@example.com", Role::Viewer).await;
    let (two, _) = new_user(app, "lock2@example.com", Role::Viewer).await;
    let (a, b) = tokio::join!(
        app.db.lock_in_order(one.id, two.id),
        app.db.lock_in_order(two.id, one.id)
    );
    a.unwrap();
    b.unwrap();
}

/// Mail server that keeps what it receives, for one email per connection.
fn mail_server(rejects_first: bool) -> (u16, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (received, emails) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (n, stream) in listener.incoming().enumerate() {
            let mut stream = stream.unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let (mut email, mut content) = (String::new(), false);
            stream.write_all(b"220 test\r\n").unwrap();
            for line in lines.map_while(Result::ok) {
                email += &format!("{line}\n");
                let answer = match line.as_str() {
                    "." => {
                        content = false;
                        received.send(std::mem::take(&mut email)).unwrap();
                        "250 ok"
                    }
                    _ if content => continue,
                    "DATA" => {
                        content = true;
                        "354 go on"
                    }
                    // This must not stop the rest.
                    _ if rejects_first && n == 0 && line.starts_with("RCPT") => "550 unknown",
                    _ => "250 ok",
                };
                if stream
                    .write_all(format!("{answer}\r\n").as_bytes())
                    .is_err()
                {
                    break;
                }
            }
        }
    });
    (port, emails)
}

fn mail_settings(port: u16) -> MailSettings {
    MailSettings {
        host: "127.0.0.1".into(),
        port,
        security: Security::None,
        login: None,
        from: "Zingy <zingy@example.com>".into(),
    }
}

// Waiting for the emails blocks one thread, and another one sends them.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sends_emails_about_requests() {
    let (port, emails) = mail_server(true);
    let mailer = Mailer::new(&mail_settings(port)).unwrap();
    let test = Email::new("someone@example.com", "Test", "It works.");
    let rejected = mailer.send(&test).await.unwrap_err();
    assert!(rejected.to_string().contains("550"));
    mailer.send(&test).await.unwrap();
    assert!(
        emails
            .recv()
            .unwrap()
            .contains("RCPT TO:<someone@example.com>")
    );

    // If the server can't encrypt, nothing is sent.
    let encrypted = MailSettings {
        security: Security::StartTls,
        ..mail_settings(port)
    };
    let encrypted = Mailer::new(&encrypted).unwrap();
    assert!(encrypted.send(&test).await.is_err());
    assert!(emails.try_recv().is_err());

    let mut app = app(Database::in_memory()).await;
    let (_, viewer) = new_user(&app, "viewer@example.com", Role::Viewer).await;
    let (editor, editor_cookie) = new_user(&app, "editor@example.com", Role::Editor).await;
    new_user(&app, "other@example.com", Role::Viewer).await;
    let mut state = crate::AppState::new(app.db.clone(), "https://zingy.test/");
    let hidden = view(&app, "/account").await.1;
    let outbox = Outbox::new(&app.db, mailer).await.unwrap();
    let sending = outbox.start();
    state.outbox = Some(outbox);
    app.router = zingy::mount(crate::routes(state.clone()));
    // Whether they want them is only asked if there are any.
    let shown = view(&app, "/account").await.1;
    assert!(!hidden.contains("/account/emails") && shown.contains("/account/emails"));
    let received = |count: usize| {
        let wait = Duration::from_secs(10);
        let mut emails: Vec<_> = (0..count)
            .map(|_| emails.recv_timeout(wait).unwrap())
            .collect();
        emails.sort_by_key(|email| email.find("viewer@").is_some());
        emails
    };

    // A new one: everyone who can handle it, each on their own.
    let body = "title=Chair%0ABcc:+x@example.com&description=Blue&priority=high";
    let r = submit(&app, "POST", "/requests", &viewer, body).await;
    let url = header(&r, "hx-redirect");
    let new = received(2);
    let to = |email: &str| {
        new.iter()
            .any(|e| e.contains(&format!("RCPT TO:<{email}>")))
    };
    assert!(to("editor@example.com") && to(EMAIL));
    for email in &new {
        assert_eq!(email.matches("RCPT").count(), 1);
        assert!(
            email.contains("Subject: #1 Chair Bcc: x@example.com: New request\n"),
            "{email}"
        );
        assert!(!email.contains("\nBcc:"));
        assert!(email.contains("Blue\n\nPriority: High\n\nhttps://zingy.test/requests/1\n"));
    }

    // A change: whoever made it and whoever has it now.
    let body = format!(
        "status=open&assigned_to={}&priority=high&version=1",
        editor.id
    );
    submit(&app, "PUT", &url, &app.cookie, &body).await;
    let change = received(2);
    assert!(change[0].contains("<editor@") && change[1].contains("<viewer@"));
    assert!(
        change
            .iter()
            .all(|email| email.contains("Updated by Test\n\nAssigned to: "))
    );

    // A comment: not whoever writes it.
    submit(
        &app,
        "POST",
        &format!("{url}/comments"),
        &editor_cookie,
        "comment=Done",
    )
    .await;
    let comment = received(1);
    assert!(comment[0].contains("<viewer@") && comment[0].contains("\nDone\n"));

    // A reminder: only for whoever has it, and nothing if they don't want emails.
    let today = chrono::Local::now().date_naive();
    let due = format!(
        "status=open&assigned_to={}&priority=high&due={today}",
        editor.id
    );
    let handle = async |app: &App, version: i32, body: &str| {
        let body = format!("{body}&version={version}");
        submit(app, "PUT", &url, &app.cookie, &body).await.status()
    };
    assert_eq!(handle(&app, 2, &due).await, StatusCode::OK);
    received(2);
    crate::requests::reminders::send(&state, today)
        .await
        .unwrap();
    crate::requests::reminders::send(&state, today)
        .await
        .unwrap();
    let reminder = &received(1)[0];
    assert!(
        reminder.contains("<editor@") && reminder.contains("Subject: 1 request needs attention")
    );
    assert!(reminder.contains(&format!(
        "Needed by {today}\nhttps://zingy.test/requests/1\n"
    )));

    // Whoever can no longer see it, or doesn't want emails, gets none.
    app.db
        .update_user(&User {
            role: Role::Viewer,
            ..editor.clone()
        })
        .await
        .unwrap();
    let none = Emails {
        changes: false,
        ..Emails::ALL
    };
    app.db
        .set_emails(app.db.get_request(1).await.unwrap().created_by, none)
        .await
        .unwrap();
    assert_eq!(
        handle(&app, 3, &due.replace("high", "low")).await,
        StatusCode::OK
    );
    let restored = User {
        version: 2,
        ..editor
    };
    assert_eq!(app.db.update_user(&restored).await.unwrap(), UserSaved::Yes);

    // When closing, the ones waiting are sent and nothing else is left.
    submit(
        &app,
        "POST",
        &format!("{url}/comments"),
        &viewer,
        "comment=Thanks",
    )
    .await;
    sending.stop().await;
    assert!(received(1)[0].contains("<editor@"));
    assert!(emails.try_recv().is_err());
}

#[test]
fn reads_mail_settings() {
    let read = |vars: &[(&str, &str)]| {
        let vars: std::collections::HashMap<_, _> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        MailSettings::read(|name| vars.get(name).cloned())
    };
    assert!(read(&[]).unwrap().is_none());
    let (host, from) = (("SMTP_HOST", "a"), ("SMTP_FROM", "a@example.com"));
    let login = [("SMTP_USER", "u"), ("SMTP_PASSWORD", "p")];
    let s = read(&[host, from, login[0], login[1]]).unwrap().unwrap();
    assert_eq!((s.port, s.security), (587, Security::StartTls));
    let s = read(&[host, from, ("SMTP_SECURITY", "tls"), ("SMTP_PORT", "2465")])
        .unwrap()
        .unwrap();
    assert_eq!((s.port, s.security), (2465, Security::Tls));
    for wrong in [
        &[host][..],
        &[host, from, login[0]],
        &[host, from, ("SMTP_SECURITY", "ssl")],
        &[host, from, ("SMTP_PORT", "x")],
    ] {
        assert!(read(wrong).is_err());
    }
    // The password would travel without encryption.
    let seen = read(&[host, from, login[0], login[1], ("SMTP_SECURITY", "none")]);
    assert!(seen.is_err() || Mailer::new(&seen.unwrap().unwrap()).is_err());
}

/// The same checks against SQL Server (LocalDB, or `TEST_DB_HOST`), in a database that is deleted afterwards.
#[tokio::test]
#[ignore = "needs SQL Server"]
async fn sql_server() {
    let password = std::env::var("TEST_DB_PASSWORD").ok();
    passes_everything(Settings {
        engine: Engine::SqlServer,
        host: std::env::var("TEST_DB_HOST").unwrap_or_else(|_| r"(localdb)\MSSQLLocalDB".into()),
        port: None,
        database: format!("zingy_test_{}", std::process::id()),
        // In a container, for example, with the certificate it made for itself.
        trust_cert: password.is_some(),
        login: password.map(|password| ("sa".into(), password)),
        sample_data: true,
    })
    .await;
}

/// The same against PostgreSQL on this computer, as `postgres` with `TEST_PG_PASSWORD`.
#[tokio::test]
#[ignore = "needs PostgreSQL"]
async fn postgres() {
    let password = std::env::var("TEST_PG_PASSWORD").expect("TEST_PG_PASSWORD");
    let port = std::env::var("TEST_PG_PORT").ok();
    passes_everything(Settings {
        engine: Engine::Postgres,
        host: "127.0.0.1".into(),
        port: port.map(|port| port.parse().unwrap()),
        database: format!("zingy_test_{}", std::process::id()),
        trust_cert: false,
        login: Some(("postgres".into(), password)),
        sample_data: true,
    })
    .await;
}

/// The same against MySQL on this computer, as `root` with `TEST_MYSQL_PASSWORD`.
#[tokio::test]
#[ignore = "needs MySQL"]
async fn mysql() {
    let password = std::env::var("TEST_MYSQL_PASSWORD").expect("TEST_MYSQL_PASSWORD");
    let port = std::env::var("TEST_MYSQL_PORT").ok();
    passes_everything(Settings {
        engine: Engine::MySql,
        host: "127.0.0.1".into(),
        port: port.map(|port| port.parse().unwrap()),
        database: format!("zingy_test_{}", std::process::id()),
        trust_cert: false,
        login: Some(("root".into(), password)),
        sample_data: true,
    })
    .await;
}

async fn passes_everything(settings: Settings) {
    // Internal errors only reach the log.
    let log = tracing_subscriber::fmt().with_max_level(tracing::Level::ERROR);
    let _ = log.with_test_writer().try_init();
    let settings = std::sync::Arc::new(settings);
    let shared = settings.clone();
    // As a separate task, a failed check still lets the database be deleted.
    let checks = tokio::spawn(async move {
        let first = Database::connect(&shared).await.unwrap();
        // Connecting again must not repeat the migrations.
        let customers = Database::connect(&shared).await.unwrap();
        drop(first);
        creates_the_first_account(&customers).await;
        let app = &app(customers).await;
        searches_and_paginates(app).await;
        receives_a_form_in_steps(app).await;
        edits_many_rows(app).await;
        filters_from_the_side(app).await;
        creates_edits_and_deletes(app).await;
        deletes_several_customers(app).await;
        imports_customers(app).await;
        notices_simultaneous_edits(app).await;
        returns_form_errors(app).await;
        rejects_cross_site_requests(app).await;
        sorts_customers(app).await;
        sorts_requests_and_users(app).await;
        changes_tabs_without_the_page(app).await;
        offers_shortcuts_in_the_list(app).await;
        chooses_from_a_list(app).await;
        answers_the_notices(app).await;
        saves_tasks(app).await;
        counts_votes(app).await;
        treats_special_characters_as_text(app).await;
        requires_signing_in(app).await;
        signs_in_and_out(app).await;
        limits_sign_in_attempts(app).await;
        invites_users(app).await;
        respects_roles(app).await;
        records_activity(app).await;
        finds_what_each_one_can_see(app).await;
        keeps_an_administrator(app).await;
        changes_own_password(app).await;
        closes_other_sessions(app).await;
        identifies_who_acts(app).await;
        organizes_requests(app).await;
        corrects_and_deletes_requests(app).await;
        attaches_files(app).await;
        shows_pictures(app).await;
        lists_files(app).await;
        returns_after_signing_in(app).await;
        notices_simultaneous_user_edits(app).await;
        keeps_field_ids_unique(app).await;
        tells_other_people_what_changed(app).await;
        shows_a_calendar(app).await;
        moves_requests_on_the_board(app).await;
        reminds_once_per_deadline(app).await;
        summarizes_and_exports_requests(app).await;
        follows_requests(app).await;
        // After the one above, which looks for its request on the first page of the list.
        crosses_requests_by_category_and_priority(app).await;
        agrees_with_other_databases(app).await;
        agrees_with_another_copy(app).await;
        keeps_what_it_is_given(app).await;
        does_the_same_thing_once(app).await;
        keeps_emails_after_a_restart(app, &shared).await;
        survives_deadlocks(app).await;
        recovers_from_lost_connections(app, &shared).await;
    });
    let result = checks.await;
    Database::drop_test_database(&settings).await.unwrap();
    result.unwrap();
}
