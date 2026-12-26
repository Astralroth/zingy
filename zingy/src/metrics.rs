use crate::{WebError, auth::digest};
use axum::{
    Router,
    extract::{MatchedPath, Request, State},
    http::{HeaderMap, Method, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use std::{
    collections::BTreeMap,
    fmt::Write,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// Up to how many seconds each group of answers takes.
const UP_TO: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

type Read = Arc<dyn Fn() -> f64 + Send + Sync>;

/// Figures for whatever watches your application, such as Prometheus: how many requests there
/// are, how long they take, how many fail and how many connections of the database are in use.
///
/// ```no_run
/// use axum::Router;
/// use zingy::Metrics;
///
/// async fn run(routes: Router) -> Result<(), Box<dyn std::error::Error>> {
///     // A random text, that only whoever asks for them has.
///     let metrics = Metrics::new(std::env::var("METRICS_TOKEN")?);
///     let routes = metrics.measuring(routes).merge(metrics.routes());
///     Ok(zingy::serve(routes, "127.0.0.1:3000").await?)
/// }
/// ```
///
/// [`Self::routes`] has `/metrics`, in the text format of Prometheus, for requests with the header
/// `Authorization: Bearer` and the token. The others receive [`WebError::NotFound`]. In
/// Prometheus, it is the `credentials` of `authorization`.
///
/// # What it says
///
/// - `zingy_requests_total`: requests answered, by `method`, `route` and `status`.
/// - `zingy_request_seconds`: how long they took, by `method` and `route`, until the answer
///   begins. A page that listens to [`Live`](crate::Live) is open for minutes, and counts as fast.
/// - `zingy_requests_in_progress`: the ones being answered now.
/// - `zingy_running_seconds`: since [`Self::new`]. If it goes down, the application has started
///   again.
/// - With `Metrics::database`, `zingy_database_connections`: the ones that are `in_use` or `idle`,
///   and `zingy_database_connections_max`.
/// - Yours, with [`Self::gauge`].
///
/// The route is the one of the code, such as `/orders/{id}`, and never the address that someone
/// opened: neither who nor what appears here. What has no route, such as a wrong address, has it
/// empty.
///
/// They are in memory: each copy of the application has its own, so ask each one for them, and not
/// the proxy in front of all of them. Starting again leaves them at zero.
#[derive(Clone)]
pub struct Metrics {
    token: Arc<[u8]>,
    started: Instant,
    measured: Arc<Mutex<Measured>>,
    gauges: Vec<Gauge>,
}

#[derive(Default)]
struct Measured {
    in_progress: u64,
    /// By route and method.
    requests: BTreeMap<(Arc<str>, &'static str), Requests>,
}

#[derive(Default)]
struct Requests {
    statuses: BTreeMap<u16, u64>,
    /// How many took up to each time of [`UP_TO`], and more than the one before.
    took: [u64; UP_TO.len()],
    seconds: f64,
}

#[derive(Clone)]
struct Gauge {
    name: String,
    /// Between braces, or nothing.
    labels: &'static str,
    about: String,
    read: Read,
}

impl Metrics {
    /// `token` is what has to know whoever asks for them: a random text, such as the one that
    /// `openssl rand -hex 32` writes.
    ///
    /// # Panics
    ///
    /// If it has less than 16 characters, or some that can't go in a header.
    pub fn new(token: impl AsRef<str>) -> Self {
        let token = token.as_ref();
        let valid = token.len() >= 16 && token.bytes().all(|b| b.is_ascii_graphic());
        assert!(
            valid,
            "the token of `Metrics` needs 16 characters or more, without spaces nor accents"
        );
        Self {
            token: digest(token).into(),
            started: Instant::now(),
            measured: Arc::default(),
            gauges: Vec::new(),
        }
    }

    /// Adds the connections of the database. Call it before [`Self::routes`].
    #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
    pub fn database(self, db: &crate::Database) -> Self {
        let name = "zingy_database_connections";
        let about = "Connections open to the database.";
        let max = format!("{name}_max");
        let (used, idle, limit) = (db.clone(), db.clone(), db.clone());
        self.with(name, "{state=\"in_use\"}", about, move || {
            used.connections().in_use
        })
        .with(name, "{state=\"idle\"}", about, move || {
            idle.connections().idle
        })
        .with(&max, "", "The most that there can be.", move || {
            limit.connections().max
        })
    }

    #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
    fn with(
        mut self,
        name: &str,
        labels: &'static str,
        about: &str,
        read: impl Fn() -> usize + Send + Sync + 'static,
    ) -> Self {
        self.gauges.push(Gauge {
            name: name.into(),
            labels,
            about: about.into(),
            read: Arc::new(move || read() as f64),
        });
        self
    }

    /// Adds one of yours, which can go up and down. Call it before [`Self::routes`]. The function
    /// is called each time that someone asks, so it has to be quick:
    ///
    /// ```no_run
    /// # use zingy::Metrics;
    /// use std::sync::{Arc, atomic::{AtomicU32, Ordering}};
    ///
    /// # fn with(metrics: Metrics) -> Metrics {
    /// let waiting = Arc::new(AtomicU32::new(0));
    /// metrics.gauge("tasks_waiting", "Orders without an answer.", move || {
    ///     waiting.load(Ordering::Relaxed).into()
    /// })
    /// # }
    /// ```
    ///
    /// # Panics
    ///
    /// If the name has something other than letters without accents, numbers and `_`, begins with a
    /// number or with `zingy_`, or is there already.
    pub fn gauge(
        mut self,
        name: &str,
        about: &str,
        read: impl Fn() -> f64 + Send + Sync + 'static,
    ) -> Self {
        let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !name.starts_with("zingy_");
        assert!(valid, "\"{name}\" is not a valid name for a gauge");
        let taken = self.gauges.iter().any(|gauge| gauge.name == name);
        assert!(!taken, "two gauges are called \"{name}\"");
        self.gauges.push(Gauge {
            name: name.into(),
            labels: "",
            about: about.into(),
            read: Arc::new(read),
        });
        self
    }

    /// Measures the requests of these routes.
    pub fn measuring(&self, routes: Router) -> Router {
        routes.layer(middleware::from_fn_with_state(self.clone(), measure))
    }

    /// `/metrics`, for whoever has the token.
    pub fn routes<S: Clone + Send + Sync + 'static>(&self) -> Router<S> {
        Router::new()
            .route("/metrics", get(answer))
            .with_state(self.clone())
    }

    fn measured(&self) -> MutexGuard<'_, Measured> {
        self.measured.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn write(&self) -> Result<String, std::fmt::Error> {
        let mut text = String::new();
        let measured = self.measured();

        let name = "zingy_requests_total";
        title(&mut text, name, "counter", "Requests answered.")?;
        for ((route, method), requests) in &measured.requests {
            let route = label(route);
            for (status, count) in &requests.statuses {
                writeln!(
                    text,
                    "{name}{{method=\"{method}\",route=\"{route}\",status=\"{status}\"}} {count}"
                )?;
            }
        }

        let name = "zingy_request_seconds";
        let about = "Time until the answer begins.";
        title(&mut text, name, "histogram", about)?;
        for ((route, method), requests) in &measured.requests {
            let labels = format!("method=\"{method}\",route=\"{}\"", label(route));
            let mut count = 0;
            for (up_to, took) in UP_TO.iter().zip(requests.took) {
                count += took;
                writeln!(text, "{name}_bucket{{{labels},le=\"{up_to}\"}} {count}")?;
            }
            let count: u64 = requests.statuses.values().sum();
            writeln!(text, "{name}_bucket{{{labels},le=\"+Inf\"}} {count}")?;
            writeln!(text, "{name}_sum{{{labels}}} {}", requests.seconds)?;
            writeln!(text, "{name}_count{{{labels}}} {count}")?;
        }

        let name = "zingy_requests_in_progress";
        title(&mut text, name, "gauge", "Requests being answered now.")?;
        writeln!(text, "{name} {}", measured.in_progress)?;
        // The functions of the application can take a while.
        drop(measured);

        let name = "zingy_running_seconds";
        title(&mut text, name, "gauge", "Time since it started.")?;
        writeln!(text, "{name} {}", self.started.elapsed().as_secs_f64())?;

        let mut before = "";
        for gauge in &self.gauges {
            if gauge.name != before {
                title(&mut text, &gauge.name, "gauge", &gauge.about)?;
            }
            before = &gauge.name;
            writeln!(text, "{}{} {}", gauge.name, gauge.labels, (gauge.read)())?;
        }
        Ok(text)
    }
}

fn title(text: &mut String, name: &str, kind: &str, about: &str) -> std::fmt::Result {
    // In a line of its own.
    let about = about.replace('\\', "\\\\").replace('\n', "\\n");
    writeln!(text, "# HELP {name} {about}\n# TYPE {name} {kind}")
}

/// A text inside the quotes of a label.
fn label(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// Whoever asks can invent others, and each one would be kept.
fn name(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::HEAD => "HEAD",
        Method::OPTIONS => "OPTIONS",
        _ => "other",
    }
}

/// Counts one less when it ends, also if whoever asked for it has gone.
struct InProgress(Metrics);

impl InProgress {
    fn new(metrics: Metrics) -> Self {
        metrics.measured().in_progress += 1;
        Self(metrics)
    }
}

impl Drop for InProgress {
    fn drop(&mut self) {
        self.0.measured().in_progress -= 1;
    }
}

async fn measure(State(metrics): State<Metrics>, request: Request, next: Next) -> Response {
    let route = request.extensions().get::<MatchedPath>();
    let route: Arc<str> = route.map_or("", MatchedPath::as_str).into();
    let method = name(request.method());
    let doing = InProgress::new(metrics);
    let start = Instant::now();
    let response = next.run(request).await;
    let took = start.elapsed();
    let mut measured = doing.0.measured();
    let requests = measured.requests.entry((route, method)).or_default();
    requests.add(response.status().as_u16(), took);
    drop(measured);
    response
}

impl Requests {
    fn add(&mut self, status: u16, took: Duration) {
        let seconds = took.as_secs_f64();
        *self.statuses.entry(status).or_default() += 1;
        self.seconds += seconds;
        if let Some(group) = UP_TO.iter().position(|up_to| seconds <= *up_to) {
            self.took[group] += 1;
        }
    }
}

async fn answer(State(metrics): State<Metrics>, headers: HeaderMap) -> Result<Response, WebError> {
    let sent = headers.get(header::AUTHORIZATION);
    let sent = sent.and_then(|value| value.to_str().ok()?.split_once(' '));
    // The digests, so that how long it takes says nothing about the token.
    let right = sent.is_some_and(|(kind, token)| {
        kind.eq_ignore_ascii_case("bearer") && digest(token.trim())[..] == metrics.token[..]
    });
    if !right {
        return Err(WebError::NotFound);
    }
    let text = metrics
        .write()
        .map_err(|error| WebError::Internal(error.to_string()))?;
    let headers = [
        (
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        ),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, text).into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::StatusCode, routing::post};
    use tower::ServiceExt;

    const TOKEN: &str = "0123456789abcdef";

    async fn ask(routes: &Router, method: &str, url: &str, token: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(url)
            .header("authorization", token)
            .body(Body::empty())
            .unwrap();
        let answer = routes.clone().oneshot(request).await.unwrap();
        let status = answer.status();
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        (status, String::from_utf8(body.unwrap().into()).unwrap())
    }

    #[tokio::test]
    async fn measures_the_requests() {
        let metrics = Metrics::new(TOKEN).gauge("tasks", "Some\nlines", || 2.5);
        let own = metrics.clone();
        let nested = Router::new().route("/{name}", get(async || "nested"));
        let routes = Router::new()
            .route("/orders/{id}", get(async || "an order"))
            .route("/save", post(async || StatusCode::UNPROCESSABLE_ENTITY))
            .route(
                "/now",
                get(async move || own.measured().in_progress.to_string()),
            )
            .route(
                "/slow",
                get(async || tokio::time::sleep(Duration::from_millis(30)).await),
            )
            .nest("/more", nested)
            .fallback(async || StatusCode::NOT_FOUND);
        let routes = metrics.measuring(routes).merge(metrics.routes());
        for (method, url) in [
            ("GET", "/orders/7?secret=1"),
            ("GET", "/orders/secret"),
            ("POST", "/save"),
            ("GET", "/slow"),
            ("GET", "/more/secret"),
            ("INVENTED", "/secret"),
        ] {
            ask(&routes, method, url, "").await;
        }
        assert_eq!(ask(&routes, "GET", "/now", "").await.1, "1");
        // Whoever asked for it has gone.
        let gone = ask(&routes, "GET", "/slow", "");
        let gone = tokio::time::timeout(Duration::from_millis(5), gone).await;
        assert!(gone.is_err());

        let (status, text) = ask(&routes, "GET", "/metrics", &format!("Bearer {TOKEN}")).await;
        assert_eq!(status, StatusCode::OK);
        for line in [
            "# TYPE zingy_requests_total counter",
            "zingy_requests_total{method=\"GET\",route=\"/orders/{id}\",status=\"200\"} 2",
            "zingy_requests_total{method=\"POST\",route=\"/save\",status=\"422\"} 1",
            "zingy_requests_total{method=\"GET\",route=\"/more/{name}\",status=\"200\"} 1",
            "zingy_requests_total{method=\"other\",route=\"\",status=\"404\"} 1",
            "zingy_request_seconds_bucket{method=\"GET\",route=\"/slow\",le=\"0.025\"} 0",
            "zingy_request_seconds_bucket{method=\"GET\",route=\"/slow\",le=\"10\"} 1",
            "zingy_request_seconds_bucket{method=\"GET\",route=\"/slow\",le=\"+Inf\"} 1",
            "zingy_request_seconds_count{method=\"GET\",route=\"/slow\"} 1",
            "zingy_requests_in_progress 0",
            "# HELP tasks Some\\nlines",
            "tasks 2.5",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        assert!(!text.contains("secret"), "{text}");
    }

    #[cfg(feature = "postgres")]
    #[tokio::test]
    #[ignore = "needs PostgreSQL"]
    async fn postgres() {
        crate::test_database::postgres("metrics", counts_the_connections).await;
    }

    #[cfg(feature = "mysql")]
    #[tokio::test]
    #[ignore = "needs MySQL"]
    async fn mysql() {
        crate::test_database::mysql("metrics", counts_the_connections).await;
    }

    #[cfg(feature = "sqlserver")]
    #[tokio::test]
    #[ignore = "needs SQL Server"]
    async fn sql_server() {
        crate::test_database::sql_server("metrics", counts_the_connections).await;
    }

    #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
    async fn counts_the_connections(db: crate::Database) {
        use crate::statements::Pooled;
        let metrics = Metrics::new(TOKEN).database(&db);
        let says = |used: usize, idle: usize| {
            let text = metrics.write().unwrap();
            let name = "zingy_database_connections";
            for line in [
                format!("{name}{{state=\"in_use\"}} {used}"),
                format!("{name}{{state=\"idle\"}} {idle}"),
                format!("{name}_max {}", db.connections().max),
            ] {
                assert!(text.lines().any(|l| l == line), "{line}\n{text}");
            }
            assert_eq!(text.matches(&format!("# TYPE {name} ")).count(), 1);
        };
        assert!(db.connections().max >= 2);
        let one = Pooled::get(&db).await.unwrap();
        let two = Pooled::get(&db).await.unwrap();
        says(2, 0);
        drop(one);
        // `sqlx` gives them back in the background.
        tokio::time::sleep(Duration::from_millis(500)).await;
        says(1, 1);
        drop(two);
    }

    #[tokio::test]
    async fn answers_only_to_whoever_has_the_token() {
        let metrics = Metrics::new(TOKEN);
        let routes = metrics.routes();
        for wrong in [
            "".to_owned(),
            TOKEN.into(),
            "Bearer".into(),
            "Bearer ".into(),
            format!("Basic {TOKEN}"),
            format!("Bearer {TOKEN}0"),
        ] {
            let (status, _) = ask(&routes, "GET", "/metrics", &wrong).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{wrong}");
        }
        for wrong in ["", "short", "with some spaces in it", "0123456789abcdé"] {
            assert!(std::panic::catch_unwind(|| Metrics::new(wrong)).is_err());
        }
        for wrong in ["", "1a", "a b", "a{", "zingy_mine", "taken"] {
            let metrics = Metrics::new(TOKEN).gauge("taken", "", || 1.0);
            let add = std::panic::AssertUnwindSafe(|| metrics.gauge(wrong, "", || 1.0));
            assert!(std::panic::catch_unwind(add).is_err(), "{wrong}");
        }
    }
}
