# ADR-0009: axum for the local JSON API

- Status: Accepted
- Date: 2026-12-04
- Milestone: 5 hardening

## Context

The product needs a local HTTP API that serves the dashboard: health, runtime mode, portfolio, orders, fills, and risk status. PROJECT_PLAN.md §13 defines typed endpoints, WebSocket/SSE for incremental updates, loopback binding, local-session authorization plus origin/CSRF protections for state-changing endpoints, and stable machine-readable schemas.

Candidate frameworks were axum (tokio-native, tower ecosystem, typed extractors), actix-web (own runtime actor model), and a hand-rolled hyper server (full control, maximum boilerplate). AGENTS.md requires new runtime dependencies to be justified in an ADR.

## Decision

Use `axum` for the local JSON API:

- One `desk-api` crate owns routing, DTOs, and the state trait; application crates keep depending inward on domain contracts.
- The API binds `127.0.0.1` by default. The bind address and port are explicit configuration; nothing is exposed publicly by default.
- The first slice is strictly read-only (health, mode, portfolio, orders, fills, risk status). State-changing endpoints arrive with the local-session authorization work described in SECURITY.md, not before.
- Responses are typed serde DTOs defined in `desk-api`, never raw domain types, so schema evolution is explicit and testable.
- No credentials are read, logged, or embedded; the API needs none in its current surface.

## Consequences

Positive:
- Async-native on the existing tokio runtime; no second runtime.
- Typed extractors keep handler contracts explicit and unit-testable without a network.
- The state trait lets tests run against fakes, keeping API tests deterministic.

Trade-offs:
- A new runtime dependency and its supply-chain surface (recorded for the Milestone 8 review).
- The read-only slice deliberately omits operator controls until authorization lands.
- WebSocket/SSE incremental updates remain future work.

## Revisit when

State-changing endpoints need authorization, or the endpoint surface outgrows a single small crate.