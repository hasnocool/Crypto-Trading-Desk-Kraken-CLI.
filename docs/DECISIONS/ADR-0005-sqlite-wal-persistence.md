# ADR-0005: SQLite in WAL mode as the initial persistence layer

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

The product persists snapshots, candidates, risk decisions, orders, fills, portfolios, experiments, audit events, and configuration versions for a single local operator. Financial state must be recoverable from persisted events and reconciled snapshots; mutable in-memory state must never be the only record of an order, fill, balance, or risk decision.

Candidate databases were SQLite (WAL mode, embedded, single-file, transactional) and PostgreSQL (via a repository boundary). The local-first, single-operator product does not need a database server, and adding one in Milestone 0 would add operational cost without a consumer.

## Decision

Use SQLite in WAL mode with explicit, versioned migrations as the initial store:

- All writes that change order, portfolio, or risk state happen inside transactions.
- Idempotency keys carry unique constraints so duplicate submissions cannot double-apply.
- Audit records are append-only; no update or delete paths exist for them.
- Timestamps are stored in UTC epoch milliseconds; local time is a display concern only.
- A repository/service boundary isolates SQLite so PostgreSQL can be introduced later if multi-user or throughput needs justify it in a new ADR.

Database access is async and non-blocking; no blocking I/O runs on runtime executor threads.

## Consequences

Positive:
- Zero-server local persistence with transactional guarantees.
- Durable, recoverable state for orders, fills, and risk decisions.
- Simple backup (single file) and clean-room reproduction of experiments.

Trade-offs:
- Single-writer concurrency ceiling; heavy concurrent writes must be bounded by design.
- Migration discipline is mandatory because the file is the operator's only copy.
- Switching databases later requires the repository boundary to have been honored.

## Revisit when

Multi-user access, higher write throughput, or operational requirements demand a server database.