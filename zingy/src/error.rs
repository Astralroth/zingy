use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

/// Error any route can return.
#[derive(Debug)]
pub enum WebError {
    NotFound,
    /// Whoever has signed in isn't allowed to do it.
    Forbidden,
    /// The detail goes to the server log, never to the browser.
    Internal(String),
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => (StatusCode::NOT_FOUND, "Not found").into_response(),
            Self::Forbidden => (StatusCode::FORBIDDEN, "Not allowed").into_response(),
            Self::Internal(detail) => {
                tracing::error!("internal error: {detail}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal error").into_response()
            }
        }
    }
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("not found"),
            Self::Forbidden => f.write_str("not allowed"),
            Self::Internal(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for WebError {}
