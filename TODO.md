# Implementation TODO

This file is the implementation queue and milestone-status source of truth. Keep it synchronized with PROJECT_PLAN.md and AGENTS.md.

## Current status

- Current milestone: 1 — Read-only Kraken market data
- Status: Public adapter scaffold committed to feat/milestone-1-kraken-public-data; verification pending
- Runtime trading capability: none
- Authentication: no API key or private route is used for market data
- Validation status: not run; this environment has no cargo, rustc or rustfmt
- Lockfile status: Cargo.lock must be regenerated on a Rust-enabled host after resolving new workspace dependencies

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

- [ ] Implement decimal-safe indicators and feature contracts.
- [ ] Add formula, boundary, timestamp-alignment and property tests.
- [ ] Implement trend, mean-reversion, breakout and no-trade baseline strategies.
- [ ] Version strategy definitions and candidate output schemas.
- [ ] Ensure all candidates refer to immutable market snapshot IDs.

## Milestone 3 — Historical backtesting and replay

- [ ] Define frozen-dataset manifest and integrity hashes.
- [ ] Implement chronological train/validation/test splits and event-driven replay.
- [ ] Model venue fees, spread, slippage, tick sizes, partial fills and unfilled orders.
- [ ] Add walk-forward, sensitivity and benchmark reports.
- [ ] Add leakage/look-ahead tests and reproducibility checks.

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
