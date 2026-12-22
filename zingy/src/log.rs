use crate::ClientIp;
use axum::{extract::Request, middleware::Next, response::Response};
use std::time::Instant;

/// Records each request. Only the path: what follows `?` can hold secrets,
/// such as password links, or what people search for.
pub async fn requests(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let client = ClientIp::find(request.headers(), request.extensions());
    let client = client.0.map_or_else(|| "-".into(), |ip| ip.to_string());
    let start = Instant::now();
    let response = next.run(request).await;
    let (status, ms) = (response.status().as_u16(), start.elapsed().as_millis());
    if status >= 500 {
        tracing::error!("{client} {method} {path} {status} {ms} ms");
    } else {
        tracing::info!("{client} {method} {path} {status} {ms} ms");
    }
    response
}
