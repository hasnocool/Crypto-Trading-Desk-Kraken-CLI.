use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::error::KrakenPublicError;
use crate::models::TickerUpdate;
use crate::parse::{parse_websocket_ticker, unix_time_millis};

const PUBLIC_WS_V2_URL: &str = "wss://ws.kraken.com/v2";

pub struct KrakenTickerStream {
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl KrakenTickerStream {
    /// Connect to Kraken's public Spot WebSocket v2 feed. No API key is used.
    pub async fn connect(symbols: &[String]) -> Result<Self, KrakenPublicError> {
        if symbols.is_empty() || symbols.len() > 50
            || symbols.iter().any(|symbol| !valid_symbol(symbol))
        {
            return Err(KrakenPublicError::InvalidParameter(
                "ticker stream requires 1-50 valid BASE/QUOTE symbols",
            ));
        }
        let (mut socket, _) = connect_async(PUBLIC_WS_V2_URL).await?;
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
        socket.send(Message::Text(request.to_string().into())).await?;
        Ok(Self { socket })
    }

    /// Receive the next ticker snapshot/update. The caller owns reconnection
    /// and must obtain a fresh snapshot after resubscribing.
    pub async fn next_update(&mut self) -> Result<Option<TickerUpdate>, KrakenPublicError> {
        loop {
            let Some(message) = self.socket.next().await else {
                return Ok(None);
            };
            match message? {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(text.as_ref())?;
                    if let Some(update) = parse_websocket_ticker(&value, unix_time_millis())? {
                        return Ok(Some(update));
                    }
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

fn valid_symbol(symbol: &str) -> bool {
    let mut parts = symbol.split('/');
    let Some(base) = parts.next() else { return false };
    let Some(quote) = parts.next() else { return false };
    parts.next().is_none()
        && !base.is_empty() && !quote.is_empty()
        && base.len() <= 12 && quote.len() <= 12
        && base.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && quote.bytes().all(|byte| byte.is_ascii_alphanumeric())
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
