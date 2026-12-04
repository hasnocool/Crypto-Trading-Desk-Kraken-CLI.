# ADR-0003: Local-first operation and non-blocking I/O

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

The first user is a single local operator. Market data, model APIs, and the Kraken CLI will introduce external failures and variable latency. The system must remain inspectable and bounded on a developer workstation.

## Decision

The first product runs locally and binds future API/dashboard services to loopback by default. Runtime network, database, and process I/O must be asynchronous and non-blocking. Concurrency, queues, subprocess output, model calls, retries, and timeouts must have explicit limits. CPU-heavy backtests and batch calculations use a bounded worker pool rather than blocking runtime executor threads.

## Consequences

Positive:
- No hosted service is required for initial testing.
- The local operator retains control of configuration and paper data.
- Backpressure and resource ceilings are part of the design rather than emergency additions.

Trade-offs:
- Async boundaries and graceful shutdown require testing.
- Local exposure still requires session, origin, and request validation once an API exists.

## Revisit when

A multi-user hosted deployment or a measured workload demonstrates that local-first persistence/API design no longer meets requirements.
