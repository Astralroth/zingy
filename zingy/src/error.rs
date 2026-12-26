use crate::language::say;
use axum::{
    http::{StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};

/// Error any route can return.
#[derive(Debug)]
#[non_exhaustive]
pub enum WebError {
    NotFound,
    /// Whoever has signed in isn't allowed to do it.
    Forbidden,
    /// Something it needs, such as the database, doesn't answer in time. Trying again
    /// later may work. The detail goes to the server log, never to the browser.
    Busy(String),
    /// The detail goes to the server log, never to the browser.
    Internal(String),
}

impl IntoResponse for WebError {
    fn into_response(self) -> Response {
        match self {
            Self::NotFound => {
                (StatusCode::NOT_FOUND, say("Not found", "No encontrado")).into_response()
            }
            Self::Forbidden => {
                (StatusCode::FORBIDDEN, say("Not allowed", "No permitido")).into_response()
            }
            Self::Busy(detail) => {
                tracing::error!("busy: {detail}");
                let later = [(RETRY_AFTER, "10")];
                (
                    StatusCode::SERVICE_UNAVAILABLE,
                    later,
                    say("Busy, try again later", "Ocupado, inténtalo más tarde"),
                )
                    .into_response()
            }
            Self::Internal(detail) => {
                tracing::error!("internal error: {detail}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    say("Internal error", "Error interno"),
                )
                    .into_response()
            }
        }
    }
}

impl std::fmt::Display for WebError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("not found"),
            Self::Forbidden => f.write_str("not allowed"),
            Self::Busy(detail) | Self::Internal(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for WebError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_to_come_back_later() {
        let r = WebError::Busy("secret".into()).into_response();
        assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(r.headers()[RETRY_AFTER], "10");
    }
}
