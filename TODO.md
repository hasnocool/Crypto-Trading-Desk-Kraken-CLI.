# Implementation TODO

This file is the implementation queue and milestone-status source of truth. Keep it synchronized with PROJECT_PLAN.md and AGENTS.md.

## Current status

- Current milestone: 0 — Project foundation and contracts
- Status: In progress (contracts, ADRs, and local validation complete; review before milestone sign-off)
- Repository mode: foundation only
- Runtime trading capability: none
- Validation status: run locally on 2026-12-04 — `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, Linux x86_64-unknown-linux-gnu; `scripts/ci.sh` passed (formatting, Clippy `-D warnings`, 23 workspace tests). Toolchain install, formatting, and a test-module import error were fixed during validation; see commit history on this branch.

## Milestone 0 — Project foundation and contracts

### Completed in this branch

- [x] Preserve the project plan and repository overview.
- [x] Create a Rust 2024 workspace with minimal dependency surface.
- [x] Add the first domain-contract crate and a small operator CLI.
- [x] Define safe execution-mode and paper-order authorization contracts.
- [x] Add fill (`PaperFill`) and append-only audit (`AuditEvent`) domain contracts with fail-closed tests.
- [x] Document architecture and trust boundaries.
- [x] Record ADR-0004 (Kraken CLI data source), ADR-0005 (SQLite persistence), ADR-0006 (dashboard), and ADR-0007 (model adapters).
- [x] Add the version-compatibility policy for the Kraken CLI and model adapters.
- [x] Add explicit security constraints and coding-agent instructions.
- [x] Add local formatting, lint, test, and CI scripts.
- [x] Add default configuration with research-only mode.
- [x] Run rustup/toolchain installation on the development host.
- [x] Run cargo fmt --all -- --check (initially failing; fixed with `cargo fmt --all`).
- [x] Run cargo test --workspace (initially failing on a test-module import error; fixed).
- [x] Run cargo clippy --workspace --all-targets -- -D warnings (passes after the import fix).
- [x] Run scripts/ci.sh and record exact results (all checks passed).
- [x] Review workspace/contracts against PROJECT_PLAN.md and resolve mismatches (fills/audit contracts, missing ADRs, and compatibility policy added).

### Remaining before Milestone 0 can be marked complete

- [ ] Independent review of the contracts, ADRs, and validation evidence against the Milestone 0 exit criteria.

## Milestone 1 — Read-only Kraken market data

- [ ] Pin and verify a supported Kraken CLI release and its command schemas.
- [ ] Implement an async process adapter with JSON-only output parsing.
- [ ] Add a public-read command allow-list for ticker, OHLC, order book, and instrument metadata.
- [ ] Add typed CLI error categories, timeouts, cancellation, bounded output, and safe retry rules.
- [ ] Add fixture-based adapter contract tests and fake process tests.
- [ ] Add data freshness, timestamp, and quality validation.
- [ ] Add the initial market explorer API/dashboard read model.
- [ ] Prove no account credentials are needed or read by research mode.

## Milestone 2 — Deterministic analytics and strategy baselines

- [ ] Implement decimal-safe indicators and feature contracts.
- [ ] Add formula, boundary, timestamp-alignment, and property tests.
- [ ] Implement trend, mean-reversion, breakout, and no-trade baseline strategies.
- [ ] Version strategy definitions and candidate output schemas.
- [ ] Ensure all candidates refer to immutable market snapshot IDs.

## Milestone 3 — Historical backtesting and replay

- [ ] Define frozen-dataset manifest and integrity hashes.
- [ ] Implement chronological train/validation/test splits and event-driven replay.
- [ ] Model venue fees, spread, slippage, tick sizes, partial fills, and unfilled orders.
- [ ] Add walk-forward, sensitivity, and benchmark reports.
- [ ] Add leakage/look-ahead tests and reproducibility checks.

## Milestone 4 — Specialist AI research team

- [ ] Define provider-neutral model interface and per-provider adapters.
- [ ] Implement typed specialist-agent contracts and JSON schema validation.
- [ ] Add bounded parallel orchestration, timeouts, cancellation, and budgets.
- [ ] Store provider, model, prompt version, snapshot, tool use, latency, and cost provenance.
- [ ] Ensure missing, invalid, or dissenting agent output cannot be interpreted as approval.
- [ ] Add evaluation against frozen historical snapshots.

## Milestone 5 — Local paper portfolio and risk engine

- [ ] Implement deterministic risk checks and explicit rejection reasons.
- [ ] Implement local paper portfolio ledger and idempotent order lifecycle.
- [ ] Add fee, spread, slippage, fill, partial-fill, stop, and target simulation.
- [ ] Add risk property tests, duplicate-order tests, restart/recovery tests, and audit events.
- [ ] Add portfolio, risk, pause, and kill dashboard views.

## Milestone 6 — Kraken paper-workspace integration

- [ ] Re-verify official Kraken CLI paper-workspace contract and supported version.
- [ ] Add a dedicated paper-only adapter and explicit workspace identity checks.
- [ ] Test the command allow-list and prove no live fallback path exists.
- [ ] Reconcile local records with Kraken paper workspace results.
- [ ] Keep unrestricted Kraken MCP tools unavailable to agents.

## Milestone 7 — Learning and forward paper validation

- [ ] Track timestamped forecasts and evaluate them by horizon.
- [ ] Separate thesis quality from execution quality.
- [ ] Add calibration, setup statistics, and post-trade evaluations.
- [ ] Record model, strategy, and prompt versions plus experiment lineage.
- [ ] Require minimum forward paper evidence and benchmark comparison before considering promotion.

## Milestone 8 — Release hardening

- [ ] Complete dependency, security, and supply-chain review.
- [ ] Add backup/restore, upgrade/rollback, and operational runbook.
- [ ] Complete failure-mode, resource, and dashboard accessibility tests.
- [ ] Verify local packaging and clean install.
- [ ] Publish limitations and validation evidence; do not promise returns.

## Explicitly out of scope

- [ ] Live trading and live order placement.
- [ ] Withdrawals, deposits, transfers, margin, leverage, and derivatives.
- [ ] Wallet custody or private-key signing.
- [ ] Autonomous modification of active strategy or risk parameters.
