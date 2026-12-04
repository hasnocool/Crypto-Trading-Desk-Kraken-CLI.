use reqwest::StatusCode;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum KrakenPublicError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("WebSocket connection failed: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),
    #[error("Timed out connecting to Kraken's public WebSocket")]
    WebSocketConnectTimeout,
    #[error("Timed out waiting for Kraken's public WebSocket snapshot")]
    WebSocketSnapshotTimeout,
    #[error("Kraken's public WebSocket closed before the requested snapshot arrived")]
    WebSocketClosed,
    #[error("Kraken returned HTTP status {0}")]
    HttpStatus(StatusCode),
    #[error("Kraken public API rate limit was reached")]
    RateLimited,
    #[error("Kraken public API returned errors: {0:?}")]
    Api(Vec<String>),
    #[error("Kraken response did not contain a result object")]
    MissingResult,
    #[error("Kraken response shape was invalid: {0}")]
    InvalidResponse(&'static str),
    #[error("Invalid market-data request: {0}")]
    InvalidParameter(&'static str),
    #[error("Response payload exceeded the configured size limit")]
    PayloadTooLarge,
    #[error("Decimal value was invalid: {0}")]
    Decimal(#[from] trading_domain::DecimalError),
    #[error("JSON response could not be decoded: {0}")]
    Json(#[from] serde_json::Error),
}
