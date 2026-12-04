#![forbid(unsafe_code)]

//! Unauthenticated Kraken Spot market-data access.
//!
//! This crate intentionally has no credential types, API signing functions,
//! account endpoints, private WebSocket feeds, or order-entry methods.

mod client;
mod error;
mod models;
mod parse;
mod rate_limit;
mod stream;

pub use client::{KrakenPublicClient, PublicClientConfig};
pub use error::KrakenPublicError;
pub use models::{
    AssetPair, BookLevel, InstrumentPair, OhlcCandle, OhlcInterval, OhlcSnapshot, OrderBook,
    Ticker, TickerEventKind, TickerUpdate,
};
pub use rate_limit::recommended_public_request_interval;
pub use stream::{KrakenTickerStream, fetch_instrument_catalogue, recommended_reconnect_delay};
