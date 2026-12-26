#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
mod shared;

#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
use crate::{Database, WebError};
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
use shared::{Shared, Timing};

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

/// When each event last happened, as a number that is another each time.
type Events = BTreeMap<String, u64>;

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
/// own permissions. It reaches whoever uses this same process. To reach the other copies of the
/// application too, create it with `Live::shared`, which needs the feature of your database.
///
/// 1. Keep one in the state, and wrap the routes with [`Self::announcing`].
/// 2. Add a route that answers [`Self::listen`], only for people who have signed in.
/// 3. Tell the pages its address with [`Site::live`](crate::Site::live).
#[derive(Clone, Debug)]
pub struct Live {
    /// `None` while it isn't known, which only happens with the ones that are shared.
    events: watch::Sender<Option<Events>>,
    #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
    shared: Option<Shared>,
}

impl Default for Live {
    fn default() -> Self {
        Self::new()
    }
}

impl Live {
    pub fn new() -> Self {
        Self {
            events: watch::Sender::new(Some(Events::new())),
            #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
            shared: None,
        }
    }

    /// Fires an event in every page. The ones in [`Actions`](crate::Actions) don't need it.
    pub fn announce(&self, event: &str) {
        #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
        if let Some(shared) = &self.shared {
            return shared.announce(event);
        }
        self.next(event);
    }

    /// Announces several and returns the number of each one, or none if they aren't known.
    async fn numbers(&self, events: &[String]) -> Vec<u64> {
        #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
        if let Some(shared) = &self.shared {
            return shared.numbers(events).await;
        }
        events.iter().map(|event| self.next(event)).collect()
    }

    /// Announces it only here, and returns its number.
    fn next(&self, event: &str) -> u64 {
        let mut number = 0;
        self.events.send_modify(|events| {
            // Never the same number again, not even after starting again.
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            let now = now.unwrap_or_default().as_millis() as u64;
            let events = events.get_or_insert_default();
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
        let mut events = self.events.subscribe();
        events.mark_changed();
        #[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
        if let Some(shared) = &self.shared {
            shared.start();
        }
        let end = Instant::now() + LIFE;
        let next = move |(mut events, mut closing): (
            watch::Receiver<Option<Events>>,
            watch::Receiver<bool>,
        )| async move {
            let data = loop {
                tokio::select! {
                    changed = events.changed() => changed.ok()?,
                    _ = closing.wait_for(|closing| *closing) => return None,
                    () = tokio::time::sleep_until(end) => return None,
                }
                if let Some(events) = &*events.borrow_and_update() {
                    break serde_json::json!(events).to_string();
                }
            };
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

#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
impl Live {
    /// Like [`Self::new`], but it also reaches the pages open in the other copies of the
    /// application, through the database that they share.
    ///
    /// ```no_run
    /// use axum::{Router, routing::get};
    /// use zingy::{Database, Live};
    ///
    /// async fn run(db: Database, routes: Router) -> Result<(), Box<dyn std::error::Error>> {
    ///     let live = Live::shared(db);
    ///     live.prepare().await?;
    ///     let listening = live.clone();
    ///     // Only for people who have signed in.
    ///     let routes = routes.route("/live", get(async move || listening.listen()));
    ///     let served = zingy::serve(live.announcing(routes), "127.0.0.1:3000").await;
    ///     // What was announced last, for the other copies.
    ///     live.finish().await;
    ///     Ok(served?)
    /// }
    /// ```
    ///
    /// The pages of the same copy know at once, and the others in about a second. While it has
    /// pages listening, however many, each copy reads a small table every second. Without any, it
    /// asks for nothing.
    ///
    /// The table has a row for each event, so use a few fixed names, such as `orders-changed`,
    /// and not one for each order. They have up to 200 characters, without spaces.
    ///
    /// The routes of [`Self::announcing`] save what they announce before answering. If the database
    /// fails just then, they answer all the same, and it is announced when the database is back.
    ///
    /// Announce a change after saving it, and not inside its transaction: the pages would ask
    /// too soon. For a change that must be announced even if the application fails just after
    /// saving it, add in the same transaction a job of `Jobs` that announces it.
    pub fn shared(db: Database) -> Self {
        Self::with(db, Timing::default())
    }

    fn with(db: Database, timing: Timing) -> Self {
        let events = watch::Sender::new(None);
        Self {
            shared: Some(Shared::new(db, events.clone(), timing)),
            events,
        }
    }

    /// Creates the table `zingy_live`, if it isn't there. Call it when the application starts.
    /// Without [`Self::shared`] it does nothing.
    pub async fn prepare(&self) -> Result<(), WebError> {
        match &self.shared {
            Some(shared) => shared.prepare().await,
            None => Ok(()),
        }
    }

    /// Waits until what has been announced is saved for the other copies, for 5 seconds at most.
    /// Call it before closing, if something in the background uses [`Self::announce`].
    pub async fn finish(&self) {
        if let Some(shared) = &self.shared {
            shared.finish().await;
        }
    }
}

async fn announce(State(live): State<Live>, request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if let Some(Announced(events)) = response.extensions_mut().remove() {
        let numbers = events.iter().zip(live.numbers(&events).await);
        let numbers: Vec<_> = numbers
            .map(|(event, number)| format!("{event}={number}"))
            .collect();
        if !numbers.is_empty()
            && let Ok(value) = HeaderValue::from_str(&numbers.join(" "))
        {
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
