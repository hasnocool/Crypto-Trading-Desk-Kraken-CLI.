# ADR-0007: Provider-neutral model adapter abstraction

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

Specialist research agents need LLM access, and the project intends to support more than one provider: a Claude-compatible API first, with Gemini and local-model adapters planned. Model providers differ in APIs, authentication, streaming behavior, pricing, and stability. Coupling agent code to one SDK would make provider changes invasive and would make it hard to record per-provider cost and latency provenance.

## Decision

Define a provider-neutral model interface in Rust and implement per-provider adapters behind it:

- The interface exposes typed request/response contracts (messages, tools, structured output) with explicit timeouts, cancellation, retries, and budgets.
- Per-provider adapters live outside the domain crate; domain code must not know any provider exists.
- Every agent run records provider, model, prompt version, token usage, latency, cost, and tool use as provenance.
- Credentials are supplied through configuration and environment allow-lists, never through arguments, prompts, fixtures, logs, or source files.
- Missing, invalid, ambiguous, or dissenting agent output is treated as "no answer" and fails closed; it is never interpreted as approval.
- Agents receive only narrow typed application tools. They cannot approve orders, change risk limits, access secrets, or run arbitrary shell commands.
- The interface is introduced in Milestone 4 with its first tested consumer; Milestone 0 records only the boundary.

## Consequences

Positive:
- Providers can be added, swapped, or priced without touching agent or domain logic.
- Cost, latency, and version provenance are first-class data.
- Unstructured model output cannot silently become a decision.

Trade-offs:
- The lowest-common-denominator interface may hide provider-specific features.
- Adapter contract tests must cover each provider's failure modes (rate limits, malformed output, refusals).
- Prompt versions become a compatibility surface requiring their own tests.

## Revisit when

A provider cannot operate within the typed interface without losing required capability, or local-model support requires different execution constraints.