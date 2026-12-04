# Architecture baseline

## Current scope

Milestone 0 established the domain-first workspace and paper-only safety contracts. Milestone 1 adds a read-only Kraken public market-data crate and CLI commands. No private account adapter, live execution implementation, agent runtime, database, HTTP server or dashboard exists yet.

## Workspace responsibilities

- trading-domain: stable, validated domain types; exact decimal values; no external I/O.
- kraken-public: unauthenticated Kraken Spot REST and public WebSocket v2 market data.
- desk-cli: operator-facing commands and health/mode presentation.

The kraken-public crate has no credential type, signing function, private route, account method or order method.

## Dependency direction

External adapters depend inward on domain contracts. The domain crate must not depend on HTTP clients, database clients, LLM SDKs, OS process APIs, exchange SDKs or dashboard code.

## Public data flow

1. Kraken REST public catalogue/ticker/OHLC/depth responses are decoded by kraken-public.
2. Kraken decimal strings and WebSocket JSON numeric tokens are converted to trading-domain Decimal.
3. The adapter returns typed market models with local receive timestamps.
4. Ticker can be converted to MarketSnapshot using a caller-supplied canonical InstrumentId and snapshot ID.
5. The future application service validates freshness, source provenance, pair identity and quality before strategy use.

## Authentication boundary

- Decimal: exact base-10 coefficient/scale value; no f32/f64 financial state.
- InstrumentId: Kraken spot instrument identity.
- MarketSnapshot: immutable timestamped market observation with quality classification.
- TradeCandidate: research hypothesis with entry, stop, target, source snapshot, strategy version, and expiry.
- RiskDecision: deterministic acceptance/rejection/defer result associated with one candidate.
- ExecutionMode: Research, Backtest, LocalPaper, KrakenPaper. No live mode exists.
- AuthorizedPaperOrder: paper-only order proposal requiring a matching approved risk decision and idempotency key.
- RiskLimits: basis-point limits validated for basic consistency.
- PaperFill: simulated fill tied to one authorized paper order; fails closed on quantity overrun, non-positive values, negative fee, or invalid timestamp.
- AuditEvent: append-only audit record with actor, category, summary, and correlation ID; validation fails closed.
All market research uses public Kraken endpoints. Authenticated private routes are not used for scanning, charts, market data, backtesting or local paper trading.

A future live-execution adapter must be separate from kraken-public. It requires a separately approved design, minimum permissions, no withdrawal capability, deterministic risk authorization, per-order limits, audit and reconciliation. The public client never falls back to private routes.

## Rate limits and concurrency

One shared KrakenPublicClient per process shares one async rate limiter across its clones. The default REST spacing is 1.1 seconds. Do not create a client per symbol or agent. Use public WebSocket subscriptions for ongoing updates rather than REST polling storms.

All runtime network, database and subprocess I/O must be async and non-blocking. Use explicit timeouts, cancellation, bounded queues, bounded task sets and backpressure. CPU-heavy backtests and batch analytics must run on a bounded worker pool.

## WebSocket lifecycle

The ticker stream uses the unauthenticated public v2 endpoint. The application layer owns reconnect, resubscription and cancellation. After reconnect, it must obtain a fresh snapshot before treating reconstructed state as complete. A quiet pair is not necessarily a disconnected feed.

## Execution path

The initial path is research candidate -> deterministic risk review -> paper-only authorization contract -> future local paper executor. Milestone 1 does not implement an order executor or live trading.

## Persistence and frontend

A future Kraken adapter must use a narrow command allow-list and explicitly named paper workspace. It must never silently switch to a live command or infer paper mode from a missing/invalid setting.

## Persistence and audit

The planned first persistence layer is SQLite with WAL and migrations, as described in PROJECT_PLAN.md. It has not been introduced in Milestone 0. Order and portfolio state must eventually be recoverable from durable events and snapshots. Audit events must be append-only and contain stable correlation IDs.

## Frontend

The dashboard is not part of Milestone 0. The planned dashboard is a local React/TypeScript client of a Rust API, bound to loopback by default. It must not host an embedded terminal or expose credentials.

## Decision records

Boundary and policy decisions live in `docs/DECISIONS/`:

- ADR-0001: Rust domain-first workspace.
- ADR-0002: Paper-only capabilities and deterministic risk authority (execution modes).
- ADR-0003: Local-first operation and non-blocking I/O.
- ADR-0004: Official Kraken CLI as the market-data source.
- ADR-0005: SQLite in WAL mode as the initial persistence layer.
- ADR-0006: Local React/TypeScript dashboard client.
- ADR-0007: Provider-neutral model adapter abstraction.

Upstream version support is governed by `docs/COMPATIBILITY.md`.
The planned first persistence layer is SQLite with WAL and migrations; it has not been introduced. The dashboard is not part of Milestone 1. The planned dashboard is a local React/TypeScript client of a Rust API bound to loopback by default.
