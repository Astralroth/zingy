//! Tests of your own application, in a few lines: it answers as if a browser asked, without a
//! network. Turn it on only for the tests:
//!
//! ```toml
//! [dev-dependencies]
//! zingy = { version = "0.1", features = ["testing"] }
//! ```
//!
//! ```
//! use axum::{Form, Router, http::StatusCode, routing::get};
//! use std::collections::HashMap;
//! use zingy::{prelude::*, testing::TestApp};
//!
//! async fn add(Form(sent): Form<HashMap<String, String>>) -> (StatusCode, Html) {
//!     match sent["text"].trim() {
//!         "" => (StatusCode::UNPROCESSABLE_ENTITY, html! { "Write something." }),
//!         text => (StatusCode::OK, html! { li { (text) } }),
//!     }
//! }
//!
//! # #[tokio::main(flavor = "current_thread")]
//! # async fn main() {
//! let page = async || html! { h1 { "New task" } };
//! let app = TestApp::new(Router::new().route("/", get(page).post(add)));
//!
//! let page = app.get("/").await;
//! page.assert_status(200).assert_text("New task");
//!
//! let answer = app.post("/").form([("text", "Milk & <b>")]).hx().await;
//! answer.assert_status(200).assert_text("Milk & <b>");
//! let answer = app.post("/").form([("text", "")]).hx().await;
//! answer.assert_status(422);
//! # }
//! ```

use crate::components::Tone;
use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::ConnectInfo,
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, StatusCode, header},
};
use serde_json::{Map, Value};
use std::{
    fmt::{self, Debug, Display, Write},
    net::SocketAddr,
    pin::Pin,
    sync::Mutex,
    time::{Duration, SystemTime},
};
use tower::ServiceExt;

const HOST: &str = "localhost:3000";
/// How much of an answer is shown when a test fails.
const SHOWN: usize = 2000;
const TOAST: &str = "zingy:toast";

/// Your application and someone who uses it with a browser, which keeps its cookies.
///
/// It doesn't follow redirects: ask for [`TestAnswer::redirect`].
pub struct TestApp {
    router: Router,
    cookies: Mutex<Vec<Cookie>>,
}

impl TestApp {
    /// With the same routes that you give to [`serve`](crate::serve): what
    /// [`mount`](crate::mount) adds takes part too.
    pub fn new(routes: Router) -> Self {
        Self {
            router: crate::mount(routes),
            cookies: Mutex::default(),
        }
    }

    /// Another browser, without cookies, in the same application: for what two people do at once.
    pub fn another_person(&self) -> Self {
        Self {
            router: self.router.clone(),
            cookies: Mutex::default(),
        }
    }

    #[track_caller]
    pub fn get(&self, url: &str) -> TestRequest<'_> {
        self.request("GET", url)
    }
    #[track_caller]
    pub fn post(&self, url: &str) -> TestRequest<'_> {
        self.request("POST", url)
    }
    #[track_caller]
    pub fn put(&self, url: &str) -> TestRequest<'_> {
        self.request("PUT", url)
    }
    #[track_caller]
    pub fn delete(&self, url: &str) -> TestRequest<'_> {
        self.request("DELETE", url)
    }

    /// With any other method. The address starts with `/`.
    #[track_caller]
    pub fn request(&self, method: &str, url: &str) -> TestRequest<'_> {
        assert!(
            url.starts_with('/') && !url.starts_with("//"),
            "write the address from the first `/` of the application: {url:?}"
        );
        let Ok(method) = method.parse() else {
            panic!("it isn't a method: {method:?}");
        };
        TestRequest {
            app: self,
            method,
            url: encode_url(url),
            fields: Vec::new(),
            files: Vec::new(),
            headers: HeaderMap::new(),
            htmx: false,
        }
    }

    /// Keeps a cookie as if the application had sent it in `Set-Cookie`. This way a test can
    /// begin signed in, with [`SessionToken::cookie`](crate::auth::SessionToken::cookie).
    pub fn set_cookie(&self, set_cookie: impl AsRef<[u8]>) {
        self.keep_cookie(set_cookie.as_ref(), "/");
    }

    fn keep_cookie(&self, set_cookie: &[u8], url: &str) {
        if let Some(cookie) = Cookie::read(&String::from_utf8_lossy(set_cookie), url) {
            let mut cookies = self.cookies.lock().unwrap();
            cookies.retain(|c| (&c.name, &c.path) != (&cookie.name, &cookie.path));
            cookies.push(cookie);
        }
    }

    /// The `Cookie` header for an address, if there is something to send.
    fn cookies_for(&self, url: &str) -> Option<HeaderValue> {
        let now = SystemTime::now();
        let mut cookies = self.cookies.lock().unwrap();
        cookies.retain(|c| c.expires.is_none_or(|end| end > now));
        let mut sent: Vec<_> = cookies.iter().filter(|c| c.is_for(url)).collect();
        // Browsers send first the ones of the longest path.
        sent.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        let pairs: Vec<_> = sent
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect();
        (!pairs.is_empty()).then(|| header_value(&pairs.join("; ")))
    }
}

/// `Domain`, `Secure` and `SameSite` don't matter here: there is only one site.
struct Cookie {
    name: String,
    value: String,
    path: String,
    expires: Option<SystemTime>,
}

impl Cookie {
    fn read(set_cookie: &str, url: &str) -> Option<Self> {
        let mut parts = set_cookie.split(';');
        let (name, value) = parts.next()?.split_once('=')?;
        // Without a path, it is for the folder of the address that sent it.
        let folder = path(url).rsplit_once('/').map_or("", |(folder, _)| folder);
        let mut cookie = Self {
            name: name.trim().into(),
            value: value.trim().into(),
            path: if folder.is_empty() { "/" } else { folder }.into(),
            expires: None,
        };
        let mut max_age = None;
        for part in parts {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "path" if value.starts_with('/') => cookie.path = value.into(),
                "expires" => cookie.expires = httpdate::parse_http_date(value).ok(),
                "max-age" => max_age = value.parse::<i64>().ok(),
                _ => {}
            }
        }
        // It counts more than `Expires`. Zero or less deletes the cookie.
        if let Some(seconds) = max_age {
            let life = Duration::from_secs(seconds.max(0) as u64);
            cookie.expires = SystemTime::now().checked_add(life);
        }
        Some(cookie)
    }

    fn is_for(&self, url: &str) -> bool {
        path(url).strip_prefix(&self.path).is_some_and(|rest| {
            rest.is_empty() || rest.starts_with('/') || self.path.ends_with('/')
        })
    }
}

fn path(url: &str) -> &str {
    url.split('?').next().unwrap_or_default()
}

struct File {
    field: String,
    name: String,
    kind: String,
    content: Vec<u8>,
}

/// What is going to be asked. `.await` sends it.
#[must_use = "it is sent with `.await`"]
pub struct TestRequest<'a> {
    app: &'a TestApp,
    method: Method,
    url: String,
    fields: Vec<(String, String)>,
    files: Vec<File>,
    headers: HeaderMap,
    htmx: bool,
}

impl<'a> TestRequest<'a> {
    /// As htmx asks for a fragment. Without this, it is the browser that opens a page or
    /// submits a form.
    pub fn hx(mut self) -> Self {
        self.htmx = true;
        self
    }

    /// Adds the fields of a form. A name can be repeated, and what is written is encoded.
    ///
    /// With `GET` and `DELETE` they go in the address, as htmx sends them.
    pub fn form<N: Display, V: Display>(
        mut self,
        fields: impl IntoIterator<Item = (N, V)>,
    ) -> Self {
        let fields = fields.into_iter();
        self.fields
            .extend(fields.map(|(name, value)| (name.to_string(), value.to_string())));
        self
    }

    /// Adds a file, chosen in the field with that name. `kind` is its type, such as `image/png`.
    pub fn file(
        mut self,
        field: &str,
        name: &str,
        kind: &str,
        content: impl Into<Vec<u8>>,
    ) -> Self {
        self.files.push(File {
            field: field.into(),
            name: name.into(),
            kind: kind.into(),
            content: content.into(),
        });
        self
    }

    /// Adds a header, or replaces the one that the browser would send.
    ///
    /// With `x-forwarded-for`, the request comes from another address: see
    /// [`ClientIp`](crate::ClientIp).
    #[track_caller]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        let Ok(name) = name.parse::<HeaderName>() else {
            panic!("it isn't the name of a header: {name:?}");
        };
        self.headers.insert(name, header_value(value));
        self
    }

    async fn send(mut self) -> TestAnswer {
        let in_url = matches!(self.method, Method::GET | Method::HEAD | Method::DELETE);
        let mut kind = "application/x-www-form-urlencoded".to_owned();
        let mut body = Vec::new();
        if in_url {
            assert!(self.files.is_empty(), "{} can't send files", self.method);
            if !self.fields.is_empty() {
                self.url
                    .push(if self.url.contains('?') { '&' } else { '?' });
                self.url.push_str(&encode_form(&self.fields));
            }
        } else if self.files.is_empty() {
            body = encode_form(&self.fields).into_bytes();
        } else {
            kind = format!("multipart/form-data; boundary={BOUNDARY}");
            body = encode_files(&self.fields, &self.files);
        }

        let (mode, dest, accept) = if self.htmx {
            ("cors", "empty", "*/*")
        } else {
            ("navigate", "document", "text/html,*/*;q=0.8")
        };
        let mut request = Request::builder()
            .method(&self.method)
            .uri(&self.url)
            .header(header::HOST, HOST)
            .header(header::ACCEPT, accept)
            .header("sec-fetch-site", "same-origin")
            .header("sec-fetch-mode", mode)
            .header("sec-fetch-dest", dest)
            // As `serve` does: there may be routes that need to know it.
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
        if self.htmx {
            request = request.header("hx-request", "true");
        }
        if !matches!(self.method, Method::GET | Method::HEAD) {
            request = request
                .header(header::ORIGIN, format!("http://{HOST}"))
                .header(header::CONTENT_TYPE, kind);
        }
        if let Some(cookies) = self.app.cookies_for(&self.url) {
            request = request.header(header::COOKIE, cookies);
        }
        let mut request = request.body(Body::from(body)).unwrap();
        // Each one replaces what was there.
        request.headers_mut().extend(self.headers);

        let answer = self.app.router.clone().oneshot(request).await;
        let (parts, body) = answer.unwrap_or_else(|never| match never {}).into_parts();
        for cookie in parts.headers.get_all(header::SET_COOKIE) {
            self.app.keep_cookie(cookie.as_bytes(), &self.url);
        }
        let mut answer = TestAnswer {
            request: format!("{} {}", self.method, self.url),
            status: parts.status,
            headers: parts.headers,
            body: None,
        };
        // Reading it would never end.
        if !answer.is("text/event-stream") {
            let Ok(body) = to_bytes(body, usize::MAX).await else {
                panic!("the answer was cut short\n{answer:?}");
            };
            answer.body = Some(body);
        }
        answer
    }
}

impl<'a> IntoFuture for TestRequest<'a> {
    type Output = TestAnswer;
    type IntoFuture = Pin<Box<dyn Future<Output = TestAnswer> + Send + 'a>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

/// What the application answered.
///
/// When a check fails, the message has the request, the status and the body. For your own
/// checks, `{answer:?}` writes the same.
pub struct TestAnswer {
    request: String,
    status: StatusCode,
    headers: HeaderMap,
    /// Nothing if it is a stream of events.
    body: Option<Bytes>,
}

impl TestAnswer {
    pub fn status(&self) -> u16 {
        self.status.as_u16()
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    /// The first header with that name, if it is there and it is text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }

    /// The body as it was sent: with HTML, tags and escaped characters included.
    ///
    /// Panics if it isn't text, or if it is a stream of events, such as the one of
    /// [`Live`](crate::Live), which has no end.
    #[track_caller]
    pub fn body(&self) -> &str {
        match std::str::from_utf8(self.bytes()) {
            Ok(text) => text,
            Err(_) => panic!("the answer isn't text\n{self:?}"),
        }
    }

    /// The body of a picture or any other file. Panics if it is a stream of events.
    #[track_caller]
    pub fn bytes(&self) -> &[u8] {
        match &self.body {
            Some(body) => body,
            None => panic!("a stream of events has no end, so it isn't read\n{self:?}"),
        }
    }

    /// Where it sends the browser: `Location` in a redirect, or `HX-Redirect`.
    pub fn redirect(&self) -> Option<&str> {
        let location = || self.header("location");
        self.header("hx-redirect")
            .or_else(|| self.status.is_redirection().then(location)?)
    }

    /// The text of the toast of [`Actions`](crate::Actions).
    pub fn toast(&self) -> Option<String> {
        Some(self.triggers().get(TOAST)?["text"].as_str()?.to_owned())
    }

    /// The names of the events of [`Actions`](crate::Actions), in alphabetical order. The ones
    /// that are only announced to other people aren't here.
    pub fn events(&self) -> Vec<String> {
        let mut names: Vec<_> = self.triggers().into_iter().map(|(name, _)| name).collect();
        names.retain(|name| name != TOAST);
        names.sort();
        names
    }

    fn triggers(&self) -> Map<String, Value> {
        let sent = self.header("hx-trigger").unwrap_or_default();
        // htmx also takes the names alone, separated by commas.
        serde_json::from_str(sent).unwrap_or_else(|_| {
            let names = sent.split(',').map(str::trim).filter(|n| !n.is_empty());
            names.map(|name| (name.into(), Value::Null)).collect()
        })
    }

    #[track_caller]
    pub fn assert_status(&self, expected: u16) -> &Self {
        self.check(self.status() == expected, || format!("status {expected}"))
    }

    #[track_caller]
    pub fn assert_header(&self, name: &str, expected: &str) -> &Self {
        let found = self.header(name);
        self.check(found == Some(expected), || {
            format!("header {name}: {expected:?}, and it is {found:?}")
        })
    }

    /// It sends the browser to that address, whether htmx made the request or not.
    #[track_caller]
    pub fn assert_redirect(&self, expected: &str) -> &Self {
        let found = self.redirect();
        self.check(found == Some(expected), || {
            format!("redirect to {expected:?}, and it is {found:?}")
        })
    }

    #[track_caller]
    pub fn assert_toast(&self, tone: Tone, text: &str) -> &Self {
        let triggers = self.triggers();
        let toast = triggers.get(TOAST);
        let same = toast.is_some_and(|t| t["tone"] == tone.class() && t["text"] == text);
        self.check(same, || {
            let found = toast.map_or("none".into(), Value::to_string);
            format!("toast {tone:?} {text:?}, and it is {found}")
        })
    }

    #[track_caller]
    pub fn assert_event(&self, name: &str) -> &Self {
        let found = self.events();
        self.check(found.iter().any(|event| event == name), || {
            format!("event {name:?}, and they are {found:?}")
        })
    }

    /// The text is there, written as people read it: `"Tom & <b>"` finds `Tom &amp; &lt;b&gt;`,
    /// and not a real `<b>`.
    ///
    /// It doesn't take the page apart: a text inside an attribute counts, and one with tags in
    /// the middle, such as `<b>3</b> of 5`, isn't found.
    #[track_caller]
    pub fn assert_text(&self, text: &str) -> &Self {
        let found = self.body().contains(&self.escape(text));
        self.check(found, || format!("text {text:?}"))
    }

    /// The opposite of [`assert_text`](Self::assert_text), with the same limits.
    #[track_caller]
    pub fn assert_no_text(&self, text: &str) -> &Self {
        self.check_missing(&self.escape(text), || format!("no text {text:?}"))
    }

    /// This piece is there exactly as it was sent, such as `id="tasks"`.
    #[track_caller]
    pub fn assert_html(&self, piece: &str) -> &Self {
        let found = self.body().contains(piece);
        self.check(found, || format!("HTML {piece:?}"))
    }

    #[track_caller]
    pub fn assert_no_html(&self, piece: &str) -> &Self {
        self.check_missing(piece, || format!("no HTML {piece:?}"))
    }

    /// What isn't HTML isn't escaped.
    fn escape(&self, text: &str) -> String {
        if self.is("text/html") {
            maud::html! { (text) }.into_string()
        } else {
            text.into()
        }
    }

    fn is(&self, kind: &str) -> bool {
        self.header("content-type")
            .is_some_and(|found| found.starts_with(kind))
    }

    #[track_caller]
    fn check(&self, fine: bool, expected: impl FnOnce() -> String) -> &Self {
        assert!(fine, "expected {}\n{self:?}", expected());
        self
    }

    #[track_caller]
    fn check_missing(&self, piece: &str, expected: impl FnOnce() -> String) -> &Self {
        if let Some(at) = self.body().find(piece) {
            // What is around it says more than the beginning.
            let start = self.body()[..at].char_indices().rev().nth(200);
            let around = &self.body()[start.map_or(0, |(start, _)| start)..];
            let around: String = around.chars().take(400 + piece.chars().count()).collect();
            let (request, status) = (&self.request, self.status);
            panic!("expected {}\n{request}: {status}\n…{around}…", expected());
        }
        self
    }
}

impl Debug for TestAnswer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{}: {}", self.request, self.status)?;
        for name in ["location", "hx-redirect", "hx-trigger"] {
            if let Some(value) = self.header(name) {
                writeln!(f, "{name}: {value}")?;
            }
        }
        let Some(body) = &self.body else {
            return f.write_str("(a stream of events)");
        };
        let Ok(body) = std::str::from_utf8(body) else {
            return write!(f, "({} bytes that aren't text)", body.len());
        };
        // In a whole page, what comes before is the same everywhere.
        let body = body.find("<main").map_or(body, |start| &body[start..]);
        match body.char_indices().nth(SHOWN) {
            Some((end, _)) => write!(f, "{}…", &body[..end]),
            None if body.is_empty() => f.write_str("(nothing in the body)"),
            None => f.write_str(body),
        }
    }
}

#[track_caller]
fn header_value(text: &str) -> HeaderValue {
    match HeaderValue::from_str(text) {
        Ok(value) => value,
        Err(_) => panic!("a header can't have this value: {text:?}"),
    }
}

/// What a browser does with an address that someone types: `%` and `&` already have a meaning.
fn encode_url(url: &str) -> String {
    let url = url.split('#').next().unwrap_or_default();
    encode(url, |b| {
        b.is_ascii_graphic() && !b"\"<>`{}\\^|".contains(&b)
    })
}

fn encode_form(fields: &[(String, String)]) -> String {
    let encode = |text: &str| {
        let plain = |b: u8| b.is_ascii_alphanumeric() || b" *-._".contains(&b);
        encode(text, plain).replace(' ', "+")
    };
    let pairs = fields.iter();
    let pairs = pairs.map(|(name, value)| format!("{}={}", encode(name), encode(value)));
    pairs.collect::<Vec<_>>().join("&")
}

fn encode(text: &str, plain: impl Fn(u8) -> bool) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if plain(b) {
            out.push(b.into());
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Long enough not to be in what is sent.
const BOUNDARY: &str = "----ZingyTestFormBoundary7MA4YWxkTrZu0gW";

fn encode_files(fields: &[(String, String)], files: &[File]) -> Vec<u8> {
    // As browsers write them, so that a name can't end the header.
    let quote = |name: &str| {
        name.replace('"', "%22")
            .replace('\r', "%0D")
            .replace('\n', "%0A")
    };
    let mut out = Vec::new();
    let mut part = |field: &str, more: &str, content: &[u8]| {
        let name = quote(field);
        let start = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"{more}\r\n\r\n"
        );
        out.extend(start.as_bytes());
        out.extend(content);
        out.extend(b"\r\n");
    };
    for (name, value) in fields {
        part(name, "", value.as_bytes());
    }
    for file in files {
        let (name, kind) = (quote(&file.name), &file.kind);
        let more = format!("; filename=\"{name}\"\r\nContent-Type: {kind}");
        part(&file.field, &more, &file.content);
    }
    out.extend(format!("--{BOUNDARY}--\r\n").as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Actions, ClientIp, HtmxRequest, Live, WebError, auth};
    use axum::{
        Form,
        extract::{Multipart, Path, RawQuery, State},
        http::Uri,
        response::{IntoResponse, Response},
        routing::{any, get, post},
    };
    use std::panic::{AssertUnwindSafe, catch_unwind};

    type Fields = Vec<(String, String)>;
    type Check = fn(&TestAnswer);

    /// Answers with the headers that came.
    async fn echo(method: Method, uri: Uri, headers: HeaderMap) -> String {
        format!("{method} {uri} {headers:?}")
    }

    async fn upload(mut form: Multipart) -> String {
        let mut out = String::new();
        while let Some(field) = form.next_field().await.unwrap() {
            let name = field.name().unwrap().to_owned();
            let file = field.file_name().map(str::to_owned);
            let kind = field.content_type().map(str::to_owned);
            let content = field.bytes().await.unwrap();
            let _ = writeln!(out, "{name} {file:?} {kind:?} {content:?}");
        }
        out
    }

    fn app(routes: Router) -> TestApp {
        TestApp::new(routes)
    }

    /// What a check says when it fails.
    fn failure(check: impl FnOnce()) -> String {
        let error = catch_unwind(AssertUnwindSafe(check)).unwrap_err();
        *error.downcast::<String>().unwrap()
    }

    #[tokio::test]
    async fn encodes_what_is_written() {
        let fields = async |Form(fields): Form<Fields>| format!("{fields:?}");
        let name = async |Path(name): Path<String>| name;
        let query = async |RawQuery(q): RawQuery| q.unwrap_or_default();
        let app = app(Router::new()
            .route("/", post(fields).put(fields).delete(query))
            .route("/query", get(fields))
            .route("/{name}", get(name)));
        let sent = [
            ("name", "Ñandú 🦤 a&b=c+d%"),
            ("id", "1"),
            ("id", "2"),
            ("", "\r\n"),
        ];
        let expected = format!("{sent:?}");
        for request in [app.post("/"), app.put("/").hx(), app.get("/query")] {
            assert_eq!(request.form(sent).await.body(), expected);
        }
        app.post("/").await.assert_status(200).assert_text("[]");
        // htmx sends these in the address, next to what it already had.
        let r = app
            .delete("/?a=1")
            .form([("id", 2)])
            .form([("b", "ñ")])
            .await;
        assert_eq!(r.body(), "a=1&id=2&b=%C3%B1");
        for url in ["/ñandú", "/%C3%B1and%C3%BA", "/ñandú?q=a b#here"] {
            app.get(url).await.assert_status(200).assert_text("ñandú");
        }
    }

    #[tokio::test]
    async fn sends_files() {
        let app = app(Router::new().route("/", post(upload)));
        let request = app.post("/").form([("title", "Ñandú")]);
        let request = request.file("file", "a\"\r\nb.png", "image/png", [0, 255]);
        let r = request.file("file", "ñ.txt", "text/plain", "hi").await;
        let expected = "title None None b\"\\xc3\\x91and\\xc3\\xba\"\n\
                        file Some(\"a%22%0D%0Ab.png\") Some(\"image/png\") b\"\\0\\xff\"\n\
                        file Some(\"ñ.txt\") Some(\"text/plain\") b\"hi\"\n";
        assert_eq!(r.body(), expected);
    }

    #[tokio::test]
    async fn asks_as_a_browser() {
        let page = async |HtmxRequest(htmx): HtmxRequest| if htmx { "piece" } else { "page" };
        let from = async |_: ConnectInfo<SocketAddr>, ip: ClientIp| ip.key();
        let app = app(Router::new()
            .route("/", get(page).post(page))
            .route("/ip", get(from))
            .route("/echo", any(echo)));
        app.get("/").await.assert_text("page");
        app.get("/").hx().await.assert_text("piece");
        let back = app
            .get("/")
            .hx()
            .header("hx-history-restore-request", "true");
        back.await.assert_text("page");
        // What `mount` adds is there.
        app.post("/")
            .await
            .assert_status(200)
            .assert_header("x-content-type-options", "nosniff");
        let other_site = app.post("/").header("Sec-Fetch-Site", "cross-site").await;
        other_site.assert_status(403);
        app.get("/_zingy/none").await.assert_status(404);

        app.get("/ip").await.assert_text("127.0.0.1");
        let far = app
            .get("/ip")
            .header("x-forwarded-for", "203.0.113.7")
            .await;
        far.assert_text("203.0.113.7");
        let r = app.request("PATCH", "/echo").await;
        r.assert_text("PATCH /echo")
            .assert_text(r#""origin": "http://localhost:3000""#);
        app.get("/echo").await.assert_no_text("\"origin\"");
    }

    #[tokio::test]
    async fn keeps_cookies_as_a_browser() {
        let set = async |RawQuery(cookie): RawQuery| {
            let cookie = cookie.unwrap().replace("%20", " ");
            [(header::SET_COOKIE, cookie)]
        };
        let read = async |headers: HeaderMap| {
            let cookie = headers.get(header::COOKIE);
            cookie.map_or(String::new(), |c| c.to_str().unwrap().into())
        };
        let app = app(Router::new()
            .route("/set", get(set))
            .route("/shop/set", get(set))
            .route("/shop", get(read))
            .route("/shopping", get(read))
            .route("/shop/cart", get(read)));
        let cookies = async |url: &str| app.get(url).await.body().to_owned();
        let keep = async |cookie: &str| app.get(&format!("/set?{cookie}")).await;

        assert_eq!(cookies("/shop").await, "");
        keep("a=1; Path=/; Max-Age=60; Secure; HttpOnly").await;
        keep("b=x=y").await;
        app.get("/shop/set?c=3").await;
        assert_eq!(cookies("/shop/cart?x=/").await, "c=3; a=1; b=x=y");
        assert_eq!(cookies("/shop").await, "c=3; a=1; b=x=y");
        assert_eq!(cookies("/shopping").await, "a=1; b=x=y");

        // Someone else has none, and doesn't change the ones of the first one.
        let other = app.another_person();
        other.set_cookie("a=other");
        assert_eq!(other.get("/shop").await.body(), "a=other");

        keep("a=2").await;
        assert_eq!(cookies("/shopping").await, "b=x=y; a=2");
        // With another path it is another cookie: the browser doesn't delete the first one.
        keep("a=; Path=/shop; Max-Age=0").await;
        assert_eq!(cookies("/shopping").await, "b=x=y; a=2");
        keep("a=; max-age=0; Expires=Fri, 31 Dec 9999 23:59:59 GMT").await;
        keep("b=; Expires=Thu, 01 Jan 1970 00:00:00 GMT").await;
        keep("nonsense").await;
        keep(&format!("d=4; Max-Age={}", i64::MAX)).await;
        assert_eq!(cookies("/shopping").await, "d=4");
        let own = app.get("/shopping").header("cookie", "mine=1").await;
        assert_eq!(own.body(), "mine=1");
    }

    #[tokio::test]
    async fn signs_in_and_out() {
        async fn home(headers: HeaderMap) -> Response {
            match auth::SessionToken::from_headers(&headers) {
                Some(_) => "Hello".into_response(),
                None => auth::redirect(&headers, "/login"),
            }
        }
        let login = async || {
            let token = auth::SessionToken::new().unwrap();
            [(header::SET_COOKIE, token.cookie(Duration::from_secs(60)))]
        };
        let logout = async || [(header::SET_COOKIE, auth::SessionToken::clear_cookie())];
        let app = app(Router::new()
            .route("/", get(home))
            .route("/login", post(login))
            .route("/logout", post(logout)));
        let other = app.another_person();
        app.get("/")
            .await
            .assert_status(303)
            .assert_redirect("/login");
        let r = app.get("/").hx().await;
        r.assert_status(200).assert_redirect("/login");
        app.post("/login").await;
        let r = app.get("/").await;
        r.assert_text("Hello");
        assert_eq!(r.redirect(), None);
        other.get("/").await.assert_redirect("/login");
        app.post("/logout").await;
        app.get("/").await.assert_redirect("/login");

        let token = auth::SessionToken::new().unwrap();
        other.set_cookie(token.cookie(Duration::from_secs(60)));
        other.get("/").await.assert_text("Hello");
    }

    #[tokio::test]
    async fn reads_toasts_and_events() {
        let actions = Actions::new()
            .toast(Tone::Success, "Ñandú \"saved\" 🦤")
            .event("tasks-changed")
            .event("a");
        let created = (StatusCode::CREATED, [(header::LOCATION, "/tasks/1")]);
        let app = app(Router::new()
            .route("/", get(async move || (actions, "done")))
            .route("/names", get(async || ([("hx-trigger", "one, two")], "")))
            .route("/none", get(async move || created)));
        let r = app.get("/").await;
        r.assert_toast(Tone::Success, "Ñandú \"saved\" 🦤")
            .assert_event("tasks-changed");
        assert_eq!(r.toast().unwrap(), "Ñandú \"saved\" 🦤");
        assert_eq!(r.events(), ["a", "tasks-changed"]);
        assert!(failure(|| _ = r.assert_toast(Tone::Danger, "x")).contains("saved"));
        assert!(failure(|| _ = r.assert_event("zingy:toast")).contains("tasks-changed"));
        assert_eq!(app.get("/names").await.events(), ["one", "two"]);
        let r = app.get("/none").await;
        assert!(r.toast().is_none() && r.events().is_empty());
        // `Location` alone doesn't move the browser.
        assert_eq!(r.redirect(), None);
    }

    #[tokio::test]
    async fn compares_texts_as_people_see_them() {
        let text = "Tom & \"Ñandú\" <b>";
        let page = async move || maud::html! { p title="x" { (text) } b { "3" } " of 5" };
        let app = app(Router::new()
            .route("/", get(page))
            .route("/plain", get(async move || text)));
        let r = app.get("/").await;
        r.assert_text(text)
            .assert_html("<p title=\"x\">Tom &amp; ")
            .assert_no_html(text)
            // A real tag isn't a text.
            .assert_no_text("<p")
            .assert_no_text("3 of 5");
        app.get("/plain").await.assert_text(text);
    }

    #[tokio::test]
    async fn says_what_failed() {
        async fn page(State(size): State<usize>) -> maud::Html {
            maud::html! { nav { "menu" } main { "ñ" (("🦤").repeat(size)) "end" } }
        }
        let broken = async || WebError::Internal("secret".into());
        let app = app(Router::new()
            .route("/", get(page))
            .route("/broken", post(broken))
            .route("/picture", get(async || [0xffu8, 0].to_vec()))
            .with_state(SHOWN));
        let r = app.post("/broken").form([("q", "ñ")]).await;
        assert_eq!(
            failure(|| _ = r.assert_status(200)),
            "expected status 200\nPOST /broken: 500 Internal Server Error\nInternal error"
        );
        // It is cut without breaking a character, and starts where pages differ.
        let r = app.get("/?q=ñ").await;
        let message = failure(|| _ = r.assert_text("other"));
        assert!(message.contains("expected text \"other\"\nGET /?q=%C3%B1: 200 OK\n<main>ñ🦤"));
        assert!(message.ends_with("🦤…") && message.chars().count() < SHOWN + 100);
        let message = failure(|| _ = r.assert_no_text("end"));
        assert!(message.ends_with("🦤end</main>…") && message.chars().count() < 700);

        let r = app.get("/picture").await;
        assert_eq!(r.bytes(), [0xff, 0]);
        assert!(failure(|| _ = r.body()).contains("(2 bytes that aren't text)"));
        for url in ["", "tasks", "//evil.example", "https://evil.example/"] {
            assert!(failure(|| _ = app.get(url)).contains("from the first `/`"));
        }
        let error = failure(|| _ = app.get("/").header("x", "a\r\nb: c"));
        assert!(error.contains("a header can't have this value"));
    }

    #[test]
    fn points_at_the_line_of_the_test() {
        use std::sync::{Arc, Mutex};
        let answer = TestAnswer {
            request: "GET /".into(),
            status: StatusCode::OK,
            headers: HeaderMap::new(),
            body: Some("here".into()),
        };
        let checks: [(u32, Check); 9] = [
            (line!(), |a| _ = a.assert_status(1)),
            (line!(), |a| _ = a.assert_header("x", "")),
            (line!(), |a| _ = a.assert_redirect("/")),
            (line!(), |a| _ = a.assert_toast(Tone::Danger, "")),
            (line!(), |a| _ = a.assert_event("x")),
            (line!(), |a| _ = a.assert_text("x")),
            (line!(), |a| _ = a.assert_no_text("here")),
            (line!(), |a| _ = a.assert_html("x")),
            (line!(), |a| _ = a.assert_no_html("here")),
        ];
        // The hook is for every test of the program: it only listens to this one.
        let me = std::thread::current().id();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (writes, before) = (seen.clone(), Arc::new(std::panic::take_hook()));
        let others = before.clone();
        std::panic::set_hook(Box::new(move |info| {
            if std::thread::current().id() == me {
                writes.lock().unwrap().push(info.location().unwrap().line());
            } else {
                others(info);
            }
        }));
        for (_, check) in checks {
            failure(|| check(&answer));
        }
        std::panic::set_hook(Box::new(move |info| before(info)));
        assert_eq!(*seen.lock().unwrap(), checks.map(|(line, _)| line));
    }

    #[tokio::test]
    async fn does_not_wait_for_a_stream() {
        let live = Live::new();
        let app = app(Router::new().route("/live", get(async move || live.listen())));
        let r = app.get("/live").await;
        r.assert_status(200)
            .assert_header("content-type", "text/event-stream");
        assert!(failure(|| _ = r.assert_no_text("x")).contains("has no end"));
    }
}
