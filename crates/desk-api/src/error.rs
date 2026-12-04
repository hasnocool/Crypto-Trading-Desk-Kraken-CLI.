//! Typed API errors with a stable machine-readable message.

use std::fmt;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApiError {
    /// A bind address outside loopback was requested.
    NonLoopbackBind,
    /// The configured address or port could not be parsed.
    InvalidBind,
    /// The backing desk state could not answer.
    StateUnavailable,
}

impl fmt::Display for ApiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonLoopbackBind => {
                formatter.write_str("bind address must be loopback (127.0.0.1, ::1, localhost)")
            }
            Self::InvalidBind => formatter.write_str("bind address or port was invalid"),
            Self::StateUnavailable => formatter.write_str("desk state was unavailable"),
        }
    }
}

impl std::error::Error for ApiError {}

impl axum::response::IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        use axum::http::StatusCode;
        let status = match self {
            Self::NonLoopbackBind | Self::InvalidBind => StatusCode::INTERNAL_SERVER_ERROR,
            Self::StateUnavailable => StatusCode::SERVICE_UNAVAILABLE,
        };
        let body = serde_json::json!({ "error": self.to_string() });
        (status, axum::Json(body)).into_response()
    }
}
