# Implementation TODO

This file is the implementation queue and milestone-status source of truth. Keep it synchronized with PROJECT_PLAN.md and AGENTS.md.

## Current status

- Current milestone: 4 — Specialist AI research team
- Status: Milestones 1-3 verified locally; Milestone 4 repaired and verified locally (Draft PR #5)
- Runtime trading capability: none
- Authentication: no API key or private route is used for market data
- Validation status: run locally on 2026-12-04 — `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1`, Linux x86_64-unknown-linux-gnu; `scripts/ci.sh` passed (formatting, Clippy `-D warnings`, 85 workspace tests). Repairs carried into this branch from lower milestones (restored CLI analyze/backtest commands, reqwest 0.13/thiserror 2.0 compile fixes, engine refactor, fixture fixes, benchmark cost alignment, walk-forward overlap bound, manifest venue derivation, look-ahead/open-position/sensitivity/expired-candidate tests) plus Milestone 4-specific repairs: fixed trading-agents compile errors (String/&str role and stance parsing, test-module imports and temporaries, serde_json Value accessor), raised the coordinator token fixture above the real prompt+schema upper bound, added the missing test-module clippy allowance, removed the unused import, aligned the Gemini step-type whitelist with the documented Interactions API, stopped reading the nonexistent Gemini finish_reason field, replaced key-shaped test literals with obviously fake ones, and hardened the evaluation hash with the actual prompt template text and agent schema version.
- Known limitations acknowledged: trading-agents has no in-repo CLI consumer yet (deferred to a later milestone); risk property tests, concurrent duplicate/crash-restart/disk-failure tests and independently sourced frozen research datasets remain open work listed below.
- Lockfile status: regenerated and committed on the Rust-enabled host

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

- [x] Run cargo fmt, cargo check, cargo test and Clippy on a Rust-enabled host; fix all failures.
- [x] Refresh and commit Cargo.lock after dependency resolution.
- [x] Audit no-look-ahead (invariance test), gap handling, partial fills, pending exits, open end-of-data positions and walk-forward windows.
- [ ] Add property tests for tick rounding, quantity capacity, fee math, cash conservation and P&L reconciliation.
- [ ] Add independently sourced frozen Kraken historical datasets and verify their manifests/hashes.
- [ ] Compare every baseline with no-trade and buy-and-hold after costs; report sample sizes, drawdown and uncertainty.
- [ ] Keep the bar-volume model explicitly labeled as an approximation, not actual exchange fill evidence.

## Milestone 4 — Specialist AI research team

- [ ] Define provider-neutral model interface and per-provider adapters.
- [ ] Implement typed specialist-agent contracts and JSON schema validation.
- [ ] Add bounded parallel orchestration, timeouts, cancellation and budgets.
- [ ] Store provider, model, prompt version, snapshot, tool use, latency and cost provenance.
- [ ] Ensure missing, invalid or dissenting agent output cannot be interpreted as approval.
- [ ] Add evaluation against frozen historical snapshots.

## Milestone 5 — Local paper portfolio and risk engine

- [ ] Implement deterministic risk checks and explicit rejection reasons.
- [ ] Implement local paper portfolio ledger and idempotent order lifecycle.
- [ ] Add fee, spread, slippage, fill, partial-fill, stop and target simulation.
- [ ] Add risk property tests, duplicate-order tests, restart/recovery tests and audit events.
- [ ] Add portfolio, risk, pause and kill dashboard views.

## Milestone 6 — Kraken paper-workspace integration

- [ ] Re-verify official Kraken CLI paper-workspace contract and supported version.
- [ ] Add a dedicated paper-only adapter and explicit workspace identity checks.
- [ ] Test the command allow-list and prove no live fallback path exists.
- [ ] Reconcile local records with Kraken paper workspace results.
- [ ] Keep unrestricted Kraken MCP tools unavailable to agents.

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
