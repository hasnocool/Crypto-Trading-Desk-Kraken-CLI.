# ADR-0001: Rust domain-first workspace

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

The product combines market data, financial calculations, agent research, paper execution, and a dashboard. These areas have different trust levels and must not share unstructured state. We need a foundation where core contracts can be tested without an exchange, LLM, or database.

## Decision

Use a Rust 2024 workspace. Put validated domain contracts in trading-domain and keep the initial operator CLI in desk-cli. Begin with the standard library only. Add runtime, serialization, persistence, and UI dependencies only when a milestone has a concrete consumer and an ADR records the trade-off.

Domain types use exact decimal coefficient/scale values for financial quantities. Domain code must not depend on exchange, network, LLM, persistence, OS process, or UI implementations.

## Consequences

Positive:
- Domain tests run without credentials or network access.
- Dependency surface and supply-chain exposure are small.
- Financial data avoids accidental binary floating-point representation.
- Future adapters can depend on stable contracts rather than leaking external DTOs inward.

Trade-offs:
- Decimal and validation contracts need deliberate evolution.
- JSON serialization is deferred until a concrete API/adapter milestone.
- The first CLI is informational rather than a full application.

## Revisit when

- A concrete asynchronous network or subprocess adapter is introduced.
- Persistence or external JSON contracts are required.
- Profiling or domain requirements show the current decimal representation is inadequate.
