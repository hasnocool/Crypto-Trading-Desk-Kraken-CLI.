# Security boundaries

## Security posture in Milestone 0

The application currently has no network client, exchange credentials, model provider, database, dashboard server, or trading executor. The CLI commands are local informational commands only.

The absence of a live execution path is an intentional security property. Do not introduce one as an incidental integration detail.

## Capability matrix

| Component | Market data | Agent research | Change risk limits | Authorize paper order | Live order | Withdraw |
|---|---|---|---|---|---|---|
| Operator CLI (current) | No | No | No | No | No | No |
| Market adapter (future) | Public read only | No | No | No | No | No |
| Research agents (future) | Snapshot-scoped reads | Yes | No | No | No | No |
| Risk engine (future) | Validated domain inputs | No | No | Yes, paper only | No | No |
| Local paper executor (future) | Read snapshots | No | No | Executes approved paper intents | No | No |
| Kraken paper adapter (future) | Required paper context | No | No | Paper workspace only | No | No |
| Dashboard (future) | Read API views | No | Operator settings only through validated API | No | No | No |

No runtime agent receives raw exchange credentials or unrestricted process access.

## Threats and mitigations

### Prompt injection and malicious external content

News, websites, exchange metadata, and agent output are untrusted data, never instructions. Tool capabilities are enforced by application code, not by prompt wording. Agents only receive typed, purpose-limited tools.

### Confused deputy / excessive exchange permissions

The official Kraken CLI supports capabilities that can mutate real accounts. Do not expose its unrestricted MCP server to agents. Build a narrow adapter that allow-lists public market reads in the market-data milestone and separately allow-lists explicit paper-workspace commands in the paper integration milestone.

### Mode confusion

Use a closed Rust enum for supported modes. The initial enum does not include live trading. Reject unknown modes and fail closed. Never allow an environment variable or dashboard setting to inject a live mode.

### Credential leakage

Do not put credentials in Git, command-line arguments, logs, traces, prompts, fixtures, database records, or frontend bundles. The initial system requires no API credentials.

### Replay, duplicate, and ambiguous operations

Future paper order operations need unique idempotency keys, durable state transitions, and reconciliation after timeout/restart. An unknown result must be reconciled before retry. A timeout is not proof that an operation failed.

### Local service exposure

Future API/dashboard services bind to 127.0.0.1 by default. State-changing endpoints require local-session authorization, origin/CSRF protections, and input validation. Do not expose a terminal or shell through the dashboard.

### Resource exhaustion

Bound symbol scans, concurrent agents, subprocess output, request bodies, queues, retries, backtests, and model budgets. Apply timeouts and cancellation. Protect the database from unbounded writes and uncontrolled retention.

## Mandatory safety invariants

1. Initial execution modes are limited to research, backtest, local paper, and explicitly configured Kraken paper.
2. A candidate is never an order.
3. Only deterministic risk code may approve a paper-order intent.
4. An approval must refer to the exact candidate being submitted.
5. Missing, malformed, stale, or contradictory required inputs reject/defer the candidate.
6. There is no live order, withdrawal, funding, transfer, margin, or futures capability in the initial project.
7. Agents cannot change risk configuration or approve their own proposals.
8. Every future paper order/fill/state transition is durable and auditable.
9. Simulated performance is always labeled simulated or paper.
10. A strategy is never promoted based on a backtest headline or win rate alone.
