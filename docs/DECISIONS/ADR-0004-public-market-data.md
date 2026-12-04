# ADR-0004: Public Kraken market data; authenticated execution kept separate

- Status: Accepted
- Date: 2026-12-04
- Milestone: 1

## Context

The desk needs current market data for research, charts, candidate analysis, historical research and local paper trading. Kraken exposes public Spot REST and WebSocket market-data interfaces that do not require an account or API key. Private account and order-entry operations use separate authenticated interfaces.

The application should not require users to create exchange API keys merely to explore markets or run paper trading. Credentials increase the impact of agent mistakes, prompt injection, local compromise and configuration errors.

## Decision

1. Use Kraken public Spot REST under /0/public for AssetPairs, Ticker, OHLC and Depth.
2. Use the unauthenticated public Spot WebSocket v2 endpoint, wss://ws.kraken.com/v2, for ticker snapshots and bid/offer updates.
3. Do not add API-Key/API-Sign headers, nonces, private WebSocket tokens, account methods or order-entry methods to kraken-public.
4. Reuse one shared public client per application process. The default REST spacing is 1.1 seconds, with a bounded timeout and response-size limit.
5. Parse price, quantity and volume values into the exact decimal domain type.
6. Keep future authenticated live account/order functionality in a separate, separately reviewed adapter and milestone. Public market data remains unauthenticated regardless of whether separate live execution is later approved.

## Consequences

Positive:
- Research, scanning, charts and local paper trading require no Kraken account or API credentials.
- AI agents do not need private exchange capabilities for analysis.
- Public and authenticated trust boundaries are visible in crate/API structure.
- Public WebSocket subscriptions can provide ongoing ticker updates without aggressive REST polling.

Trade-offs:
- Public REST has IP-based rate limits; callers must share a limiter and avoid per-symbol request storms.
- WebSocket consumers must handle disconnects, reconnect and resubscribe.
- Public market data is not the same as account state or an execution guarantee.
- Kraken REST and WebSocket pair naming conventions differ and need explicit mapping.

## Revisit when

A separate live-execution milestone is approved. Do not expand this public adapter to include authenticated operations.
