use crate::hx::Announced;
use axum::{
    Router,
    extract::{Request, State},
    http::{HeaderName, HeaderValue},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
};
use futures_util::stream;
use std::{
    collections::BTreeMap,
    convert::Infallible,
    sync::LazyLock,
    time::{Duration, SystemTime},
};
use tokio::{sync::watch, time::Instant};

/// How long a page can listen before asking again, which checks its session.
const LIFE: Duration = Duration::from_secs(10 * 60);

/// Tells whoever made the change what was announced, and with which number: their page is
/// already up to date.
const ANNOUNCED: HeaderName = HeaderName::from_static("zingy-announced");

/// Open pages that listen would keep the application from closing.
static CLOSING: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::Sender::new(false));

pub(crate) fn close() {
    CLOSING.send_replace(true);
}

/// Makes the pages that other people have open reload what someone changes.
///
/// Only the names of the events travel: each page asks again for what it shows, with its
/// own permissions. It reaches whoever uses this same process, not other copies of the
/// application.
///
/// 1. Keep one in the state, and wrap the routes with [`Self::announcing`].
/// 2. Add a route that answers [`Self::listen`], only for people who have signed in.
/// 3. Tell the pages its address with [`Site::live`](crate::Site::live).
#[derive(Clone, Debug)]
pub struct Live(watch::Sender<BTreeMap<String, u64>>);

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

impl Live {
    pub fn new() -> Self {
        Self(watch::Sender::new(BTreeMap::new()))
    }

    /// Fires an event in every page. The ones in [`Actions`](crate::Actions) don't need it.
    pub fn announce(&self, event: &str) {
        self.next(event);
    }

    /// The same, and returns its number.
    fn next(&self, event: &str) -> u64 {
        let mut number = 0;
        self.0.send_modify(|events| {
            // Never the same number again, not even after starting again.
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            let now = now.unwrap_or_default().as_millis() as u64;
            let last = events.entry(event.into()).or_default();
            *last = now.max(*last + 1);
            number = *last;
        });
        number
    }

    /// Announces the events of the responses of these routes.
    pub fn announcing(&self, routes: Router) -> Router {
        routes.layer(middleware::from_fn_with_state(self.clone(), announce))
    }

    /// Keeps the response open and sends when each event last happened, at the start and
    /// after each change. That way, whoever was away knows what they missed.
    pub fn listen(&self) -> Response {
        let mut events = self.0.subscribe();
        events.mark_changed();
        let end = Instant::now() + LIFE;
        let next = move |(mut events, mut closing): (
            watch::Receiver<BTreeMap<String, u64>>,
            watch::Receiver<bool>,
        )| async move {
            tokio::select! {
                changed = events.changed() => changed.ok()?,
                _ = closing.wait_for(|closing| *closing) => return None,
                () = tokio::time::sleep_until(end) => return None,
            }
            let data = serde_json::json!(*events.borrow_and_update()).to_string();
            Some((
                Ok::<_, Infallible>(Event::default().data(data)),
                (events, closing),
            ))
        };
        let events = stream::unfold((events, CLOSING.subscribe()), next);
        // So that nginx doesn't keep them until there are many.
        let headers = [("x-accel-buffering", "no"), ("cache-control", "no-store")];
        let events = Sse::new(events).keep_alive(KeepAlive::default());
        (headers, events).into_response()
    }
}

async fn announce(State(live): State<Live>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if let Some(Announced(events)) = response.extensions_mut().remove() {
        let numbers: Vec<_> = events
            .iter()
            .map(|event| format!("{event}={}", live.next(event)))
            .collect();
        if let Ok(value) = HeaderValue::from_str(&numbers.join(" ")) {
            response.headers_mut().insert(ANNOUNCED, value);
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Actions;
    use axum::{body::Body, routing::get};
    use futures_util::StreamExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn announces_what_changes() {
        let live = Live::new();
        live.announce("before");
        let listening = live.clone();
        let routes = Router::new()
            .route("/quiet", get(async || "nothing"))
            .route("/live", get(async move || listening.listen()))
            .route(
                "/change",
                get(async || (Actions::new().event("items").announce("others"), "done")),
            );
        let routes = live.announcing(routes);
        let get = async |url: &str| {
            let request = Request::get(url).body(Body::empty()).unwrap();
            routes.clone().oneshot(request).await.unwrap()
        };
        let mut body = get("/live").await.into_body().into_data_stream();
        let mut heard = async || {
            let wait = tokio::time::timeout(Duration::from_millis(200), body.next()).await;
            let data = String::from_utf8(wait.ok()??.unwrap().into()).unwrap();
            let json = data.trim().strip_prefix("data: ").unwrap();
            Some(serde_json::from_str::<BTreeMap<String, u64>>(json).unwrap())
        };
        let start = heard().await.unwrap();
        assert_eq!(start.keys().collect::<Vec<_>>(), ["before"]);
        assert!(get("/quiet").await.headers().get(ANNOUNCED).is_none());
        assert!(heard().await.is_none());

        let r = get("/change").await;
        let announced = r.headers()[ANNOUNCED].to_str().unwrap().to_owned();
        // Only the ones for its own page.
        assert_eq!(r.headers()["hx-trigger"], "{\"items\":true}");
        let first = heard().await.unwrap();
        let expected = format!("items={} others={}", first["items"], first["others"]);
        assert_eq!(announced, expected);
        assert_eq!(first.len(), 3);
        get("/change").await;
        let second = heard().await.unwrap();
        assert!(second["items"] > first["items"] && second["before"] == first["before"]);
    }
}
