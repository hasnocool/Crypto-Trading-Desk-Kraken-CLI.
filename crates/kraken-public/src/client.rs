use std::time::Duration;

use futures_util::StreamExt;
use reqwest::{Client, StatusCode};
use serde_json::Value;
use url::Url;

use crate::error::KrakenPublicError;
use crate::models::{AssetPair, OhlcInterval, OhlcSnapshot, OrderBook, Ticker};
use crate::parse::{
    parse_asset_pairs, parse_ohlc, parse_order_book, parse_ticker, unix_time_millis,
};
use crate::rate_limit::{PublicRateLimiter, recommended_public_request_interval};

const DEFAULT_BASE_URL: &str = "https://api.kraken.com/0/public/";
const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct PublicClientConfig {
    pub request_interval: Duration,
    pub request_timeout: Duration,
    pub user_agent: String,
}

impl Default for PublicClientConfig {
    fn default() -> Self {
        Self {
            request_interval: recommended_public_request_interval(),
            request_timeout: Duration::from_secs(12),
            user_agent: format!("kraken-ai-trading-desk/{}", env!("CARGO_PKG_VERSION")),
        }
    }
}

#[derive(Clone)]
pub struct KrakenPublicClient {
    http: Client,
    base_url: Url,
    limiter: std::sync::Arc<PublicRateLimiter>,
}

impl KrakenPublicClient {
    pub fn new() -> Result<Self, KrakenPublicError> {
        Self::with_config(PublicClientConfig::default())
    }

    pub fn with_config(config: PublicClientConfig) -> Result<Self, KrakenPublicError> {
        if config.request_interval < recommended_public_request_interval() {
            return Err(KrakenPublicError::InvalidParameter(
                "public REST request interval must be at least 1.1 seconds",
            ));
        }
        if config.request_timeout.is_zero() {
            return Err(KrakenPublicError::InvalidParameter(
                "public REST request timeout must be greater than zero",
            ));
        }
        let base_url = Url::parse(DEFAULT_BASE_URL)
            .map_err(|_| KrakenPublicError::InvalidResponse("invalid built-in Kraken URL"))?;
        Self::build(base_url, config)
    }

    fn build(base_url: Url, config: PublicClientConfig) -> Result<Self, KrakenPublicError> {
        if !base_url.path().ends_with('/') {
            return Err(KrakenPublicError::InvalidParameter(
                "public API base URL must end with a slash",
            ));
        }
        let http = Client::builder()
            .user_agent(config.user_agent)
            .timeout(config.request_timeout)
            .build()?;
        Ok(Self {
            http,
            base_url,
            limiter: std::sync::Arc::new(PublicRateLimiter::new(config.request_interval)),
        })
    }

    pub async fn asset_pairs(&self) -> Result<Vec<AssetPair>, KrakenPublicError> {
        let result = self.get_public("AssetPairs", &[]).await?;
        parse_asset_pairs(&result)
    }

    pub async fn ticker(&self, pair: &str) -> Result<Ticker, KrakenPublicError> {
        let pair = normalize_rest_pair(pair)?;
        let result = self
            .get_public("Ticker", &[("pair", pair.as_str())])
            .await?;
        parse_ticker(&result, unix_time_millis())
    }

    pub async fn ohlc(
        &self,
        pair: &str,
        interval: OhlcInterval,
    ) -> Result<OhlcSnapshot, KrakenPublicError> {
        let pair = normalize_rest_pair(pair)?;
        let interval = interval.minutes().to_string();
        let params = [("pair", pair.as_str()), ("interval", interval.as_str())];
        let result = self.get_public("OHLC", &params).await?;
        parse_ohlc(&result)
    }

    pub async fn order_book(&self, pair: &str, depth: u16) -> Result<OrderBook, KrakenPublicError> {
        if !(1..=500).contains(&depth) {
            return Err(KrakenPublicError::InvalidParameter(
                "order-book depth must be between 1 and 500",
            ));
        }
        let pair = normalize_rest_pair(pair)?;
        let depth = depth.to_string();
        let params = [("pair", pair.as_str()), ("count", depth.as_str())];
        let result = self.get_public("Depth", &params).await?;
        parse_order_book(&result, unix_time_millis())
    }

    async fn get_public(
        &self,
        endpoint: &str,
        params: &[(&str, &str)],
    ) -> Result<Value, KrakenPublicError> {
        let permit = self.limiter.acquire().await;
        let url = self
            .base_url
            .join(endpoint)
            .map_err(|_| KrakenPublicError::InvalidResponse("failed to build endpoint URL"))?;

        // No credentials or auth headers are added. This client addresses only
        // Kraken's public Spot REST base path. Keep the limiter permit until
        // request initiation and response headers complete.
        // reqwest 0.13 removed RequestBuilder::query, so the query string is
        // built on the URL itself with the url crate.
        let mut url = url;
        if !params.is_empty() {
            let mut query = url.query_pairs_mut();
            for (key, value) in params {
                query.append_pair(key, value);
            }
        }
        let response = self.http.get(url).send().await?;
        drop(permit);
        let status = response.status();
        if status == StatusCode::TOO_MANY_REQUESTS {
            return Err(KrakenPublicError::RateLimited);
        }
        if !status.is_success() {
            return Err(KrakenPublicError::HttpStatus(status));
        }
        if response
            .content_length()
            .is_some_and(|size| size > MAX_RESPONSE_BYTES as u64)
        {
            return Err(KrakenPublicError::PayloadTooLarge);
        }
        // Stream the body in bounded chunks instead of buffering an untrusted
        // response of unknown size in memory.
        let mut response_stream = response.bytes_stream();
        let mut body = Vec::new();
        while let Some(chunk) = response_stream.next().await {
            let chunk = chunk?;
            if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err(KrakenPublicError::PayloadTooLarge);
            }
            body.extend_from_slice(&chunk);
        }

        let envelope: Value = serde_json::from_slice(&body)?;
        let errors = envelope.get("error").and_then(Value::as_array).ok_or(
            KrakenPublicError::InvalidResponse("missing Kraken error array"),
        )?;
        if !errors.is_empty() {
            let messages = errors
                .iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect::<Vec<_>>();
            if messages
                .iter()
                .any(|message| message.to_ascii_lowercase().contains("rate limit"))
            {
                return Err(KrakenPublicError::RateLimited);
            }
            return Err(KrakenPublicError::Api(messages));
        }
        envelope
            .get("result")
            .cloned()
            .ok_or(KrakenPublicError::MissingResult)
    }

    #[cfg(test)]
    pub(crate) fn for_test(base_url: Url) -> Result<Self, KrakenPublicError> {
        Self::build(
            base_url,
            PublicClientConfig {
                request_interval: Duration::ZERO,
                ..PublicClientConfig::default()
            },
        )
    }
}

fn normalize_rest_pair(pair: &str) -> Result<String, KrakenPublicError> {
    let input = pair.trim();
    let compact = if let Some((base, quote)) = input.split_once('/') {
        if base.is_empty() || quote.is_empty() || quote.contains('/') {
            return Err(KrakenPublicError::InvalidParameter(
                "pair must be REST alias or one BASE/QUOTE symbol",
            ));
        }
        format!("{base}{quote}")
    } else {
        if input.contains('/') {
            return Err(KrakenPublicError::InvalidParameter(
                "pair must be REST alias or one BASE/QUOTE symbol",
            ));
        }
        input.to_owned()
    };
    let normalized = compact.to_ascii_uppercase();
    if normalized.is_empty()
        || normalized.len() > 32
        || !normalized.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(KrakenPublicError::InvalidParameter(
            "pair must contain only alphanumeric Kraken symbol characters",
        ));
    }
    Ok(normalized
        .strip_prefix("BTC")
        .map(|rest| format!("XBT{rest}"))
        .unwrap_or(normalized))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use serde_json::json;
    use url::Url;
    use wiremock::matchers::{method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::{KrakenPublicClient, normalize_rest_pair};

    #[test]
    fn normalizes_btc_to_kraken_xbt_alias() {
        assert_eq!(normalize_rest_pair("BTC/USD").expect("valid"), "XBTUSD");
        assert_eq!(normalize_rest_pair("XBT/USD").expect("valid"), "XBTUSD");
    }

    #[test]
    fn rejects_untrusted_pair_input() {
        assert!(normalize_rest_pair("BTC/USD?foo=bar").is_err());
        assert!(normalize_rest_pair("BTC//USD").is_err());
        assert!(normalize_rest_pair("BTC/USD/ETH").is_err());
        assert!(normalize_rest_pair("").is_err());
    }

    #[tokio::test]
    async fn ticker_uses_public_route_without_auth_headers() {
        let server = MockServer::start().await;
        let body = json!({
            "error": [],
            "result": {
                "XXBTZUSD": {
                    "a": ["100.20", "1", "1.0"],
                    "b": ["100.10", "1", "1.0"],
                    "c": ["100.15", "0.01"],
                    "v": ["10", "20"],
                    "h": ["101", "102"],
                    "l": ["99", "98"],
                    "o": "99.5"
                }
            }
        });
        Mock::given(method("GET"))
            .and(path("/0/public/Ticker"))
            .and(query_param("pair", "XBTUSD"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;

        let base = Url::parse(&format!("{}/0/public/", server.uri())).expect("valid URL");
        let client = KrakenPublicClient::for_test(base).expect("test client");
        let ticker = client.ticker("BTC/USD").await.expect("public ticker");
        assert_eq!(ticker.last.to_string(), "100.15");

        let requests = server.received_requests().await.expect("captured request");
        assert_eq!(requests.len(), 1);
        assert!(requests[0].headers.get("API-Key").is_none());
        assert!(requests[0].headers.get("API-Sign").is_none());
    }

    #[tokio::test]
    async fn parses_kraken_rate_limit_error() {
        let server = MockServer::start().await;
        let body = json!({"error": ["EAPI:Rate limit exceeded"]});
        Mock::given(method("GET"))
            .and(path("/0/public/Ticker"))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;

        let base = Url::parse(&format!("{}/0/public/", server.uri())).expect("valid URL");
        let client = KrakenPublicClient::for_test(base).expect("test client");
        assert!(matches!(
            client.ticker("XBTUSD").await,
            Err(crate::KrakenPublicError::RateLimited)
        ));
    }
}
