# Architecture baseline

## Current scope

Milestone 0 established the domain-first workspace and paper-only safety contracts. Milestone 1 adds a read-only Kraken public market-data crate and CLI commands. Milestone 2 adds pure exact-decimal analytics and research-only strategy baselines. Milestone 3 adds frozen historical datasets, deterministic event-driven backtesting and reproducible research reports. Milestone 4 adds bounded provider-neutral, snapshot-scoped specialist research and frozen agent evaluation. No private account adapter, live execution implementation, database, HTTP server or dashboard exists yet.

## Workspace responsibilities

- trading-domain: stable, validated domain types; exact decimal values; no external I/O.
- kraken-public: unauthenticated Kraken Spot REST and public WebSocket v2 market data.
- desk-cli: operator-facing commands and health/mode presentation.
- trading-analytics: pure exact-decimal OHLCV indicators; no I/O or wall-clock access.
- trading-strategy: deterministic baseline rules and snapshot-linked research candidates; no order authorization or execution.
- trading-backtest: strict local OHLCV ingestion, canonical dataset manifests, replay, simulated fills and research reports; no exchange connectivity or order API.
- trading-agents: typed specialist research contracts, Gemini/loopback llama.cpp adapters, bounded async coordination and frozen evaluation; no tools, exchange access or execution authority.
- trading-paper: deterministic Decimal risk sizing, crate-private paper authorization, local long-only Spot order/fill lifecycle, event-sourced ledger and bounded async JSONL persistence; no Kraken connectivity or live execution.

The kraken-public crate has no credential type, signing function, private route, account method or order method.

## Analytics and strategy data flow

1. The application fetches public Kraken ticker and OHLC data through kraken-public.
2. It excludes the in-progress final OHLC candle and maps completed candles to trading-analytics OhlcvBar values with candle-close timestamps.
3. trading-analytics validates series geometry and ordering and calculates indicators using Decimal.
4. trading-strategy receives completed bars, a validated MarketSnapshot, an explicit evaluation timestamp and versioned configuration.
5. It rejects stale snapshots/series and emits either NoTrade or a long-only TradeCandidate proposal linked to the exact snapshot ID.
6. Candidate output is research-only; deterministic risk code in a later milestone is the only paper-order authorization boundary.
7. trading-backtest evaluates only completed bars, creates candidate snapshots at each historical close, and schedules entry no earlier than the following bar open.
8. The simulator applies explicit costs, tick rounding and per-bar volume caps, and writes a stable report tied to the frozen dataset hash and experiment ID.

Indicator calculations use at most 12-decimal output precision (trailing zeros are normalized away) and documented half-away-from-zero rounding. Return volatility is not annualized; timeframe-dependent annualization remains the caller's responsibility.

## Specialist research data flow

1. The application chooses a validated immutable snapshot and a bounded list of evidence items with source IDs and timestamps.
2. `trading-agents` validates the evidence, a single requested forecast horizon and builds role-specific prompts. The coordinator's `as_of_ms` must exactly equal the snapshot observation timestamp. Evidence is treated as untrusted quoted data.
3. The coordinator preflights model request count, bounded input size, output-token reservations and worst-case estimated cost.
4. Provider adapters perform async model completion with response-size limits, timeouts and redirects/proxy routing disabled. Gemini uses its fixed Interactions API endpoint with `store: false`, no declared tools and `generation_config.tool_choice=none`; llama.cpp is loopback-only.
5. The strict response parser verifies schema version, role, snapshot identity, exact requested horizon, confidence bounds, exact response keys and evidence allow-list references. Only a Gemini Interaction with `status=completed` proceeds; other statuses and any tool-use step fail closed, while available usage metadata is preserved.
6. Valid reports retain provider/model/prompt/snapshot provenance. Invalid, missing, timed-out or budget-exceeded outputs remain incomplete; unknown provider billing is separately counted. Session cancellation records whether a task entered dispatch, so queued futures that never sent requests are not counted as potentially billable.
7. Research aggregation exposes stance counts and disagreement only. It cannot create a candidate, change risk settings or authorize/execute orders.
8. Frozen evaluation stores future-return labels separately from the prompt inputs and compares each specialist's predictions on chronological historical cases.

The agent crate has no tools or arbitrary URL access. It does not receive a Kraken client or account credentials. The caller selects exactly which provider/spec bindings are available for each run.

## Dependency direction

External adapters depend inward on domain contracts. The domain crate must not depend on HTTP clients, database clients, LLM SDKs, OS process APIs, exchange SDKs or dashboard code. `trading-agents` depends inward on `trading-domain`; provider HTTP clients remain inside the agent crate and do not enter domain/strategy/backtest.

## Public data flow

1. Kraken REST public catalogue/ticker/OHLC/depth responses are decoded by kraken-public.
2. Kraken decimal strings and WebSocket JSON numeric tokens are converted to trading-domain Decimal.
3. The adapter returns typed market models with local receive timestamps.
4. Ticker can be converted to MarketSnapshot using a caller-supplied canonical InstrumentId and snapshot ID.
5. The future application service validates freshness, source provenance, pair identity and quality before strategy use.

## Authentication boundary

All market research uses public Kraken endpoints. Authenticated private routes are not used for scanning, charts, market data, backtesting or local paper trading.

A future live-execution adapter must be separate from kraken-public. It requires a separately approved design, minimum permissions, no withdrawal capability, deterministic risk authorization, per-order limits, audit and reconciliation. The public client never falls back to private routes.

## Rate limits and concurrency

One shared KrakenPublicClient per process shares one async rate limiter across its clones. The default REST spacing is 1.1 seconds. Do not create a client per symbol or agent. Use public WebSocket subscriptions for ongoing updates rather than REST polling storms.

All runtime network, database and subprocess I/O must be async and non-blocking. Use explicit timeouts, cancellation, bounded queues, bounded task sets and backpressure. CPU-heavy backtests and batch analytics must run on a bounded worker pool. The backtest crate itself performs no network or file I/O. Model calls are async and bounded by provider timeout, concurrency and request/cost budgets; cancellation drops unfinished provider futures.

## WebSocket lifecycle

The ticker stream uses the unauthenticated public v2 endpoint. The application layer owns reconnect, resubscription and cancellation. After reconnect, it must obtain a fresh snapshot before treating reconstructed state as complete. A quiet pair is not necessarily a disconnected feed.

## Execution path

The initial path is research candidate -> deterministic risk review -> paper-only authorization contract -> future local paper executor. Milestone 1 does not implement an order executor or live trading.

## Persistence and frontend

The planned first persistence layer is SQLite with WAL and migrations; it has not been introduced. The dashboard is not part of Milestone 1. The planned dashboard is a local React/TypeScript client of a Rust API bound to loopback by default.
