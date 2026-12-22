use crate::{ClientIp, assets::STARTED_PATH};
use axum::{extract::Request, middleware::Next, response::Response};
use std::time::Instant;

/// Who made a request, for the log. Insert it in the extensions of the response.
/// Better a number than a name or an email: logs are kept and copied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Actor(pub String);

/// Records each request. Only the path: what follows `?` can hold secrets,
/// such as password links, or what people search for.
pub async fn requests(request: Request, next: Next) -> Response {
    // Every page asks for it all the time with `cargo dev`.
    if request.uri().path() == STARTED_PATH {
        return next.run(request).await;
    }
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let client = ClientIp::find(request.headers(), request.extensions());
    let client = client.0.map_or_else(|| "-".into(), |ip| ip.to_string());
    let start = Instant::now();
    let response = next.run(request).await;
    let actor = response.extensions().get().map_or("-", |Actor(name)| name);
    let (status, ms) = (response.status().as_u16(), start.elapsed().as_millis());
    if status >= 500 {
        tracing::error!("{client} {actor} {method} {path} {status} {ms} ms");
    } else {
        tracing::info!("{client} {actor} {method} {path} {status} {ms} ms");
    }
    response
}
