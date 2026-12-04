# Implementation TODO

This file is the implementation queue and milestone-status source of truth. Keep it synchronized with PROJECT_PLAN.md and AGENTS.md.

## Current status

- Current milestone: 5 — Local paper portfolio and deterministic risk engine (all milestones 0-5 merged to main)
- Status: Milestones 0–6 reviewed, repaired where the stacked branches were never built against their own pinned dependencies, validated locally, and merged (PRs #1-#8 all MERGED); Milestone 6 adds live Kraken spot paper trading
- Runtime trading capability: local paper simulation only; no live execution
- Authentication: no API key or private route is used for market data
- Validation status: run locally on 2026-12-04 — `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`, Linux x86_64-unknown-linux-gnu; `scripts/ci.sh` passes on `main` and on every milestone branch (formatting, Clippy `-D warnings`, 118 workspace tests on `main`). Cross-milestone repairs: every branch failed `cargo fmt --check`, clippy lints from the current toolchain, or compilation against its own pinned `reqwest 0.13`/`thiserror 2.0`/`serde` workspace dependencies; tests that never ran were fixed (duplicate-timestamp gap fixture, ATR-driven non-positive stop fixtures, per-fill minimum-notional disagreement, partial-fill stop flow); the Milestone 2 hardening (property tests, indicator timestamp-alignment tests, VWAP zero-volume handling, typed validation causes, exact default constants) was restored across the stack during merge resolution.
- Lockfile status: regenerated and committed on the Rust-enabled host
- Open work after Milestone 5: complete and merged to `main` (PR #7) — seeded risk-invariant property tests (600 scenarios); resilience tests for concurrent duplicate submissions, journal replay recovery, and persistence-failure latching; three independently sourced live public-Kraken OHLCV fixture sets (720 completed candles each) verified by hash and deterministic replay; and the local read-only JSON API (`desk serve`, loopback-only, ADR-0009) plus the React/TypeScript/Vite dashboard client (ADR-0006), with the dashboard build wired into `scripts/ci.sh`.

## Milestone 0 — Project foundation and contracts

### Completed in branch history

- [x] Create a Rust 2024 workspace and trading-domain contract crate.
- [x] Define exact decimal, instrument, market snapshot, candidate and paper-only authorization contracts.
- [x] Document architecture, security boundaries and ADRs.
- [x] Add a local operator CLI and local verification scripts.

### Remaining verification gates

- [ ] Run cargo fmt --all -- --check.
- [ ] Run cargo test --workspace.
- [ ] Run cargo clippy --workspace --all-targets -- -D warnings.
- [ ] Refresh and commit Cargo.lock after dependency resolution.
- [ ] Review domain contracts against PROJECT_PLAN.md.

## Milestone 1 — Read-only Kraken public market data

### Implemented in this branch; verification pending

- [x] Add kraken-public with a public-only asynchronous REST client.
- [x] Use only public /0/public routes for AssetPairs, Ticker, OHLC and Depth.
- [x] Normalize BTC REST pair aliases to Kraken's XBT convention.
- [x] Parse REST strings and WebSocket JSON numeric tokens into exact Decimal values.
- [x] Add shared asynchronous public REST request pacing with a conservative 1.1-second cadence, holding the slot permit through request initiation.
- [x] Add request timeout, bounded response size and typed HTTP/API/rate-limit errors.
- [x] Add public WebSocket v2 ticker subscribe and typed snapshot/update parsing for every item in each data array, preserving Kraken's RFC3339 source timestamp.
- [x] Add public WebSocket v2 instrument-channel snapshot parsing and a CLI catalogue command.
- [x] Add a 12-second connection timeout and application-level JSON ping every 45 seconds; application layer owns reconnect and resubscribe.
- [x] Add CLI commands for pair catalogue, ticker, OHLC and order-book reads.
- [x] Add parser fixtures and an HTTP mock test asserting no API-Key/API-Sign headers.
- [x] Document public-only data access and the separately authenticated future execution boundary.

### Remaining before Milestone 1 can be marked complete

- [ ] Run cargo fmt, cargo test, Clippy and scripts/ci.sh on a Rust-enabled host.
- [ ] Regenerate and commit Cargo.lock from the resolved dependency graph.
- [ ] Verify public REST endpoints from a network-enabled host against current Kraken responses.
- [ ] Verify WebSocket v2 subscription, snapshots, updates, client keepalive ping, heartbeat handling and reconnect/resubscribe against Kraken.
- [ ] Add application-service freshness policy and stale-data rejection before strategy use.
- [ ] Add tests for HTTP 429, non-success status, invalid JSON, streamed oversized payload and WebSocket disconnect.
- [ ] Ensure the application creates one shared REST client per process and reuses it across tasks.

## Milestone 2 — Deterministic analytics and strategy baselines

### Implemented in this branch; verification pending

- [x] Add checked Decimal multiplication, division, absolute value and square root with explicit output scale and rounding.
- [x] Add validated OHLCV bars with strict candle-close timestamp ordering and OHLC geometry checks.
- [x] Implement SMA and SMA-seeded EMA.
- [x] Implement Wilder RSI and ATR with defined flat/gain-only behavior.
- [x] Implement MACD with signal line and histogram.
- [x] Implement rolling VWAP from typical price and volume.
- [x] Implement rolling population standard deviation of close-to-close returns (not annualized).
- [x] Implement Bollinger bands using population standard deviation.
- [x] Define 12-decimal indicator output precision and half-away-from-zero rounding boundaries.
- [x] Add trend-following, mean-reversion, breakout and no-trade baseline rules.
- [x] Emit long-only research candidates with ATR-based stops and configured reward/risk targets.
- [x] Preserve the exact source MarketSnapshot ID, instrument and strategy ID/version in candidate output.
- [x] Require explicit evaluation time and reject stale snapshots or stale completed-bar series.
- [x] Add a public-only CLI analysis command using completed OHLC candles followed by a fresh Kraken ticker snapshot.
- [x] Add deterministic formula, edge-case, timestamp, strategy-control and snapshot-identity tests.

### Remaining before Milestone 2 can be marked complete

- [ ] Run cargo check, cargo fmt, cargo test and Clippy on a Rust-enabled host; fix all compiler/lint failures.
- [ ] Regenerate and commit Cargo.lock after dependency resolution.
- [ ] Add property tests for Decimal arithmetic, indicator ranges, monotonicity and rounding.
- [ ] Add CLI/service integration fixtures for each REST interval and the final in-progress candle exclusion.
- [ ] Freeze historical datasets and compare each baseline with no-trade and appropriate benchmarks after fee/spread/slippage assumptions.
- [ ] Add immutable strategy configuration manifests and reproducible experiment result records.
- [ ] Do not label any baseline profitable or execution-ready based on implementation tests.

## Milestone 3 — Historical backtesting and replay

### Implemented scaffold on feat/milestone-3-backtesting-replay; verification pending

- [x] Add strict bounded OHLCV CSV ingestion with exact Decimal parsing.
- [x] Freeze canonical OHLCV datasets with versioned SHA-256 manifests and integrity rechecks.
- [x] Reject malformed OHLC, irregular intervals, missing bars and non-monotonic timestamps.
- [x] Add non-overlapping chronological train/validation/test splits.
- [x] Add expanding-history walk-forward windows; pre-test bars are indicators-only warm-up.
- [x] Add next-candle-open entry after a completed-candle signal; no same-close fills.
- [x] Model explicit fees, adverse half-spread, slippage, tick rounding and per-candle volume participation.
- [x] Model partial entry, partial exit, unfilled orders and pending exits.
- [x] Resolve same-candle stop/target ambiguity conservatively using stop-first ordering.
- [x] Add equity, return, drawdown, win-rate, profit-factor, fee and buy-and-hold benchmark reporting.
- [x] Add bounded parameter-sensitivity execution and deterministic experiment IDs.
- [x] Add stable line-oriented report export and local-only `desk backtest` CLI.

### Remaining before Milestone 3 can be marked complete

- [ ] Run cargo fmt, cargo check, cargo test and Clippy on a Rust-enabled host; fix all failures.
- [ ] Refresh and commit Cargo.lock after dependency resolution.
- [ ] Add property tests for tick rounding, quantity capacity, fee math, cash conservation and P&L reconciliation.
- [ ] Add independently sourced frozen Kraken historical datasets and verify their manifests/hashes.
- [ ] Audit no-look-ahead, gap handling, partial fills, pending exits, open end-of-data positions and all walk-forward windows.
- [ ] Compare every baseline with no-trade and buy-and-hold after costs; report sample sizes, drawdown and uncertainty.
- [ ] Keep the bar-volume model explicitly labeled as an approximation, not actual exchange fill evidence.

## Milestone 4 — Specialist AI research team

### Implemented scaffold on feat/milestone-4-specialist-research-agents; verification pending

- [x] Add a provider-neutral async ModelProvider interface.
- [x] Add Gemini Interactions API provider with header-only key handling, JSON-schema output and no tools.
- [x] Add local llama.cpp OpenAI-compatible provider restricted to loopback hosts.
- [x] Add six specialist roles: market regime, technical, microstructure, news context, strategy critic and risk critic.
- [x] Add strict typed JSON output contract; reject extra fields, invalid confidence/horizon, wrong role/snapshot and unknown evidence IDs.
- [x] Treat every evidence summary as untrusted quoted data and limit agent inputs to caller-supplied evidence.
- [x] Add bounded asynchronous parallel orchestration, per-call/session timeouts and cancellation by dropping unfinished futures.
- [x] Preflight request count, estimated input bytes/tokens, output reservations and worst-case cost.
- [x] Record provider, requested/reported model, prompt version, snapshot, reference time, latency, usage, estimated cost and tool-use status.
- [x] Record failed attempts with unknown provider billing separately; incomplete/over-budget runs have insufficient-evidence stance.
- [x] Add frozen chronological research sets with SHA-256 manifests and forward-return labels isolated from prompts.
- [x] Add per-role accuracy, coverage, confidence gap and confusion matrix evaluation.
- [x] Document provider setup, security boundaries, limitations and ADR-0005.

### Remaining before Milestone 4 can be marked complete

- [ ] Run cargo fmt, cargo check, cargo test and Clippy on a Rust-enabled host; fix all failures.
- [ ] Refresh and commit Cargo.lock after dependency resolution.
- [ ] Add fake HTTP contract tests for Gemini Interactions and llama.cpp payloads, status handling, response limits, redirects and no-proxy policy.
- [ ] Add timeout/cancellation, tool-call, over-token-limit, unknown-cost and budget-boundary tests.
- [ ] Verify selected provider account pricing, model support, retention/zero-data-retention settings and structured-output behavior.
- [ ] Add adversarial prompt-injection fixtures and validate all roles against untrusted evidence.
- [ ] Freeze independently sourced historical snapshot/evidence cases with correct forward-label timestamps/horizons; evaluate chronological out-of-sample accuracy, coverage and calibration.
- [ ] Review provider-reported model identity limitations; a Gemini model alias is not necessarily the resolved backend revision.
- [ ] Keep agent tools, durable agent storage/UI, strategy mutation, risk approval and direct order execution out of scope; paper execution is a separate deterministic subsystem.

## Milestone 5 — Local paper portfolio and risk engine

- [x] Add local-only deterministic Decimal risk checks and a crate-private paper authorization capability.
- [x] Add a schema-versioned event ledger and long-only simulated Spot orders/fills.
- [x] Add bounded asynchronous JSONL persistence and a persistence-failing closed session wrapper.
- [x] Add operator CLI controls for paper journal init/status/pause/resume/kill.
- [ ] Run Rust format/check/test/Clippy and refresh Cargo.lock on a Rust-enabled host.
- [ ] Add property, concurrency, crash/restart and disk-failure tests; build dashboard/API.

Status: implementation scaffold committed in Draft PR #6; Milestones 1–5 remain unverified until the stated validation gates pass.

## Milestone 6 — Kraken paper-workspace integration

- [x] Re-verify official Kraken CLI paper-workspace contract and supported version (kraken-cli 0.5.1, verified end-to-end; see the verification log in docs/COMPATIBILITY.md).
- [x] Add a dedicated paper-only adapter and explicit workspace identity checks (crate `kraken-paper`; mode marker and workspace identity enforced before every mutation).
- [x] Test the command allow-list and prove no live fallback path exists (15 adapter contract tests against a fake executable; live-order variants are unrepresentable in the command enum).
- [x] Reconcile local records with Kraken paper workspace results (`desk kraken paper reconcile` compares local balances/fills against the workspace).
- [x] Keep unrestricted Kraken MCP tools unavailable to agents (the Kraken MCP server is not used; the adapter is the only integration path).

Verified live on 2026-12-04: `desk kraken paper init desk-live-1`, a market buy of
0.001 BTC filled at the live price (48,506.458, 0.26% simulated fee), and
status/balance/history matched the workspace. Paper trading needs no API keys.

## Milestone 7 — Learning and forward paper validation

- [ ] Track timestamped forecasts and evaluate them by horizon.
- [ ] Separate thesis quality from execution quality.
- [ ] Add calibration, setup statistics and post-trade evaluations.
- [ ] Record model, strategy and prompt versions plus experiment lineage.
- [ ] Require minimum forward paper evidence and benchmark comparison before considering promotion.

## Milestone 8 — Release hardening

- [ ] Complete dependency, security and supply-chain review.
- [ ] Add backup/restore, upgrade/rollback and operational runbook.
- [ ] Complete failure-mode, resource and dashboard accessibility tests.
- [ ] Verify local packaging and clean install.
- [ ] Publish limitations and validation evidence; do not promise returns.

## Explicitly out of scope

- [ ] Live trading and live order placement.
- [ ] Withdrawals, deposits, transfers, margin, leverage and derivatives.
- [ ] Wallet custody or private-key signing.
- [ ] Autonomous modification of active strategy or risk parameters.


