# ADR-0002: Paper-only capabilities and deterministic risk authority

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

The official Kraken CLI is capable of interacting with live exchange accounts. AI agents can produce incorrect, stale, manipulated, or overconfident outputs. Prompt instructions alone cannot safely prevent an agent from invoking a dangerous tool if that tool is available to it.

## Decision

The initial product exposes only research, backtest, local-paper, and explicitly configured Kraken-paper modes. There is no live-trading mode in the domain enum and no live order or withdrawal implementation in the workspace.

AI agents are researchers and proposal authors only. A deterministic Rust risk service is the sole authority allowed to approve paper order intents. The initial domain contract for a paper order requires a validated candidate, a matching approved risk decision, positive quantity and price, and an idempotency key.

The future Kraken integration must be a narrow adapter with command allow-lists. The unrestricted Kraken MCP server is not exposed to agents.

## Consequences

Positive:
- The system cannot accidentally turn a configuration typo into live trading.
- Risk rules are enforced outside the model's reasoning.
- Paper-order intent is structurally separated from candidate research.
- Exchange credentials are not required for initial milestones.

Trade-offs:
- Direct live execution is intentionally unavailable.
- Kraken paper integration requires additional contract and failure-mode testing.
- The paper risk approval contract will need additional inputs as sizing, portfolio exposure, and fill simulation are implemented.

## Revisit when

Only through a separately scoped future proposal and security review. Passing paper-trading performance gates does not automatically authorize live trading.
