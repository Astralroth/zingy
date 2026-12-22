use axum::{extract::Request, middleware::Next, response::Response};
use std::time::Instant;

/// Records each request. Only the path: what follows `?` can hold secrets,
/// such as password links, or what people search for.
pub async fn requests(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let start = Instant::now();
    let response = next.run(request).await;
    let (status, ms) = (response.status().as_u16(), start.elapsed().as_millis());
    if status >= 500 {
        tracing::error!("{method} {path} {status} {ms} ms");
    } else {
        tracing::info!("{method} {path} {status} {ms} ms");
    }
    response
}
