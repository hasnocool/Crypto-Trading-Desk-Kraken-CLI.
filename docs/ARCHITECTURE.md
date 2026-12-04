# Architecture baseline

## Scope

Milestone 0 creates the workspace and domain contracts only. There is no exchange adapter, agent runtime, database, HTTP server, dashboard, strategy engine, or order executor yet.

The product architecture and delivery scope remain defined in PROJECT_PLAN.md. This file records the current dependency direction and rules for the next milestones.

## Dependency direction

The first workspace contains:

- trading-domain: stable domain vocabulary and validated data contracts.
- desk-cli: operator-facing entry point, currently limited to help, version, mode, and doctor.

Future adapters and application services must depend inward on domain contracts. The domain crate must not depend on HTTP clients, database clients, LLM SDKs, operating-system process APIs, exchange SDKs, or dashboard code.

## Domain contracts introduced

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

These are foundational contracts, not a complete trading model. Add fields only when a real consumer and invariant are known. Keep external JSON/API DTOs separate from domain types.

## Planned service boundaries

When a milestone requires them, introduce services for market data, analytics, strategies, risk, local paper execution, backtesting, agent orchestration, learning, storage, and the local API. Do not add placeholder crates ahead of their first tested use.

## Concurrency and I/O

All runtime network, database, and subprocess I/O must be async and non-blocking. Use explicit timeouts, cancellation, bounded queues, bounded task sets, and backpressure. CPU-heavy backtests and batch analytics must run on a bounded worker pool rather than blocking async executor threads.

Per-portfolio and per-order state transitions must be serialized or transactionally guarded. Independent market symbols and research tasks may run concurrently within explicit resource budgets.

## Market facts and model outputs

Market data is authoritative only when timestamped, source-tagged, validated, and fresh for the intended timeframe. LLM statements are untrusted analysis, not market facts.

An agent report must identify the snapshot IDs it consumed. A trade candidate must identify the immutable snapshot, strategy ID/version, timeframe/horizon, expiry, entry, invalidation, stop, target, cost assumptions, evidence, and counter-evidence.

Risk authorization is deterministic and separate from agent consensus. Agent approval never substitutes for risk authorization.

## Execution path

The initial path is research candidate -> deterministic risk review -> paper-only authorization contract -> future paper executor.

The initial code does not contain an executor. No code in this milestone can send exchange orders.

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
