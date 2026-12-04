use std::collections::VecDeque;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio::time::{Instant, Interval, MissedTickBehavior, interval_at, timeout};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::error::KrakenPublicError;
use crate::models::TickerUpdate;
use crate::parse::{parse_websocket_ticker, unix_time_millis};

const PUBLIC_WS_V2_URL: &str = "wss://ws.kraken.com/v2";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(12);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(45);

pub struct KrakenTickerStream {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    keepalive: Interval,
    next_ping_id: u32,
    pending_updates: VecDeque<TickerUpdate>,
}

impl KrakenTickerStream {
    /// Connect to Kraken's public Spot WebSocket v2 feed. No API key is used.
    pub async fn connect(symbols: &[String]) -> Result<Self, KrakenPublicError> {
        if symbols.is_empty()
            || symbols.len() > 50
            || symbols.iter().any(|symbol| !valid_symbol(symbol))
        {
            return Err(KrakenPublicError::InvalidParameter(
                "ticker stream requires 1-50 valid BASE/QUOTE symbols",
            ));
        }

        let (mut socket, _) = timeout(CONNECT_TIMEOUT, connect_async(PUBLIC_WS_V2_URL))
            .await
            .map_err(|_| KrakenPublicError::WebSocketConnectTimeout)??;

        let request = json!({
            "method": "subscribe",
            "params": {
                "channel": "ticker",
                "symbol": symbols,
                "event_trigger": "bbo",
                "snapshot": true
            },
            "req_id": 1
        });
        socket
            .send(Message::Text(request.to_string().into()))
            .await?;

        // Keep a persistent application-level ping interval across next_update
        // calls. The 45-second interval is our proactive connection-health policy.
        let mut keepalive = interval_at(Instant::now() + KEEPALIVE_INTERVAL, KEEPALIVE_INTERVAL);
        keepalive.set_missed_tick_behavior(MissedTickBehavior::Skip);

        Ok(Self {
            socket,
            keepalive,
            next_ping_id: 2,
            pending_updates: VecDeque::new(),
        })
    }

    /// Receive the next ticker snapshot/update.
    ///
    /// The application owns reconnect/resubscribe and must obtain a fresh
    /// snapshot after reconnect. This method sends an application-level
    /// JSON ping every 45s while waiting, even when no ticker changes arrive.
    pub async fn next_update(&mut self) -> Result<Option<TickerUpdate>, KrakenPublicError> {
        loop {
            if let Some(update) = self.pending_updates.pop_front() {
                return Ok(Some(update));
            }

            tokio::select! {
                _ = self.keepalive.tick() => {
                    // Spot WebSocket v2 uses an application-level JSON ping;
                    // it is distinct from a protocol-level Ping control frame.
                    let req_id = self.next_ping_id;
                    self.next_ping_id = self.next_ping_id.wrapping_add(1).max(2);
                    let ping = json!({"method": "ping", "req_id": req_id});
                    self.socket.send(Message::Text(ping.to_string().into())).await?;
                }
                message = self.socket.next() => {
                    let Some(message) = message else {
                        return Ok(None);
                    };

                    match message? {
                        Message::Text(text) => {
                            let value: Value = serde_json::from_str(text.as_ref())?;
                            self.pending_updates.extend(
                                parse_websocket_ticker(&value, unix_time_millis())?
                            );
                        }
                        Message::Ping(payload) => {
                            self.socket.send(Message::Pong(payload)).await?;
                        }
                        Message::Close(_) => return Ok(None),
                        Message::Binary(_) | Message::Pong(_) => {}
                        _ => {}
                    }
                }
            }
        }
    }
}

fn valid_symbol(symbol: &str) -> bool {
    let mut parts = symbol.split('/');
    let Some(base) = parts.next() else {
        return false;
    };
    let Some(quote) = parts.next() else {
        return false;
    };
    parts.next().is_none()
        && !base.is_empty()
        && !quote.is_empty()
        && base.len() <= 12
        && quote.len() <= 12
        && base.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && quote.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// Fetch the public WebSocket v2 instrument snapshot.
///
/// This channel supplies the authoritative v2 Spot pair symbols (for example
/// BTC/USD). REST AssetPairs.wsname remains useful alias metadata, but this
/// snapshot is the source used to validate current v2 subscription symbols.
/// Tokenized assets are explicitly excluded.
pub async fn fetch_instrument_catalogue()
-> Result<Vec<crate::models::InstrumentPair>, KrakenPublicError> {
    let (mut socket, _) = timeout(CONNECT_TIMEOUT, connect_async(PUBLIC_WS_V2_URL))
        .await
        .map_err(|_| KrakenPublicError::WebSocketConnectTimeout)??;

    let request = json!({
        "method": "subscribe",
        "params": {
            "channel": "instrument",
            "execution_venue": "international",
            "include_tokenized_assets": false,
            "snapshot": true
        },
        "req_id": 2
    });
    socket
        .send(Message::Text(request.to_string().into()))
        .await?;

    timeout(CONNECT_TIMEOUT, async {
        loop {
            let Some(message) = socket.next().await else {
                return Err(KrakenPublicError::WebSocketClosed);
            };
            match message? {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(text.as_ref())?;
                    if let Some(pairs) = crate::parse::parse_instrument_catalogue(&value)? {
                        return Ok(pairs);
                    }
                }
                Message::Ping(payload) => {
                    socket.send(Message::Pong(payload)).await?;
                }
                Message::Close(_) => return Err(KrakenPublicError::WebSocketClosed),
                Message::Binary(_) | Message::Pong(_) => {}
                _ => {}
            }
        }
    })
    .await
    .map_err(|_| KrakenPublicError::WebSocketSnapshotTimeout)?
}

/// Exponential reconnect delay capped at 30 seconds. Caller should add jitter.
pub fn recommended_reconnect_delay(attempt: u32) -> Duration {
    Duration::from_secs(1_u64 << attempt.min(5)).min(Duration::from_secs(30))
}

#[cfg(test)]
mod tests {
    use super::{recommended_reconnect_delay, valid_symbol};
    use std::time::Duration;

    #[test]
    fn validates_websocket_symbols() {
        assert!(valid_symbol("BTC/USD"));
        assert!(!valid_symbol("BTCUSD"));
        assert!(!valid_symbol("BTC/USD/ETH"));
        assert!(!valid_symbol("BTC /USD"));
    }

    #[test]
    fn reconnect_delay_is_bounded() {
        assert_eq!(recommended_reconnect_delay(0), Duration::from_secs(1));
        assert_eq!(recommended_reconnect_delay(2), Duration::from_secs(4));
        assert_eq!(recommended_reconnect_delay(100), Duration::from_secs(30));
    }
}
