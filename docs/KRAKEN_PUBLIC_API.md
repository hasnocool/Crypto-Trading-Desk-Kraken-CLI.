# Kraken public market-data integration

## Authentication policy

All research and market-data access uses public, unauthenticated Kraken Spot interfaces. Public market data does not require an account or API key. The kraken-public crate does not configure credentials, API-Key/API-Sign headers, nonces, private WebSocket tokens, or authenticated endpoint paths.

Public REST base URL: https://api.kraken.com/0/public/

Public WebSocket v2 endpoint: wss://ws.kraken.com/v2

The authenticated REST and private WebSocket interfaces are separate and are not used by this crate.

## REST endpoints

| Operation | HTTP endpoint | Purpose |
|---|---|---|
| Instrument catalogue | GET /AssetPairs | Pair names, base/quote assets, precision and order constraints |
| Ticker | GET /Ticker | Bid/ask, last price, 24-hour volume, high/low and open |
| OHLC | GET /OHLC | Candlesticks for supported intervals |
| Order book | GET /Depth | Public bid and ask levels |

Every method is rooted under /0/public/. There are no account, balance, private order, funding, transfer or withdrawal methods.

## Pair naming

Kraken legacy REST endpoints commonly use aliases such as XBTUSD. The CLI accepts XBTUSD and slash-separated XBT/USD. BTC/USD is accepted as a convenience input and normalized to XBTUSD for REST requests.

Use the public REST AssetPairs catalogue to resolve REST pair_key, altname and the documented WebSocket symbol alias in wsname. Kraken's public WebSocket v2 instrument channel additionally provides current active/tradeable pair reference data and the exact v2 symbol values (for example BTC/USD). The crate exposes a public instrument-channel snapshot helper so the application can validate and populate its v2 watchlist. Prefer the instrument-channel symbol for v2 subscriptions and do not guess symbols from REST keys.

## OHLC limitations

Kraken's public OHLC endpoint returns a maximum of 720 candles for the requested interval. Its final row is the current, not-yet-finalized interval; the domain model marks it with is_current_interval so backtests can exclude it from finalized history.

For longer historical research, use Kraken's downloadable OHLCVT archive or construct candles from the public Trades endpoint. The latter is not currently implemented in this crate.

## Rate limits and resource controls

Kraken documents public REST limits as IP-based; Trades and OHLC are additionally pair-scoped. Kraken's support guidance says one request per second or less should stay within normal public REST limits. The adapter uses a conservative 1.1-second cadence across calls made through one shared client.

- Construct one KrakenPublicClient per app process and clone it where needed; clones share the limiter.
- The limiter keeps the reservation lock until the HTTP request has been initiated and response headers arrive, preventing delayed tasks from creating a burst.
- Do not construct one client per symbol or agent.
- Do not fan out REST polling across all pairs. Use public WebSocket subscriptions for ongoing ticker updates.
- Treat HTTP 429 and Kraken error-array rate-limit responses as typed RateLimited errors.
- The caller owns bounded retry/backoff and scheduling; do not retry rapidly.
- The REST client uses a 12-second request timeout and an 8 MiB response-body limit.
- A separately created client has its own limiter; process-wide composition must therefore share one client instance.

## WebSocket v2 ticker

The stream connects to the public v2 endpoint and subscribes to the ticker channel with event_trigger=bbo and snapshot=true. The stream has a maximum of 50 symbols per connection.

- Public WebSocket ticker data is unauthenticated.
- Subscription acknowledgements and heartbeat messages are ignored by the ticker consumer.
- Snapshot and update payloads are returned as typed TickerUpdate values, preserving Kraken's RFC3339 source timestamp when provided. Keep this separate from local receive time.
- The stream sends Kraken's documented application-level JSON ping (`{"method":"ping"}`) every 45 seconds as a proactive connection-health check. This is distinct from a protocol-level WebSocket Ping control frame.
- The connection attempt has a 12-second timeout.
- On disconnect, the app must reconnect with bounded exponential backoff and resubscribe.
- A fresh snapshot is required after reconnect before the app can treat reconstructed local state as complete.
- A quiet market should not be mistaken for a dead connection; Kraken can send heartbeat messages even when a pair does not update.
- The current stream provides one connection; the application layer owns reconnection, subscription lifecycle, and cancellation.

## Exact financial values and timestamps

REST decimal strings and WebSocket JSON number tokens are parsed into trading-domain Decimal. Financial prices and quantities are not stored as f32 or f64.

REST ticker data does not include a per-field exchange event timestamp. The adapter records the local receive time; do not mistake that timestamp for the exchange event time. OHLC candle timestamps are exchange-provided Unix seconds.

The API returns market observations, not guaranteed executable prices. Fees, spread, slippage, market impact and fill simulation belong to later strategy and paper-execution milestones.

## Future authenticated live trading

The public market-data adapter remains unauthenticated even if a separate live-trading feature is approved.

Any future live adapter must:
- Live in a separate crate from kraken-public.
- Have a separately approved architecture/security milestone.
- Use least-privilege API key permissions and never request withdrawal capability.
- Keep credentials out of agents, prompts, logs, command arguments, fixtures and frontend bundles.
- Expose narrowly scoped private account/order capabilities only to a deterministic application service.
- Require risk authorization, operator approval controls, per-order limits, audit records and reconciliation.
- Never be used as a fallback when public market data fails.
