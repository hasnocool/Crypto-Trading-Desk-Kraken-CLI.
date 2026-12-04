# Security boundaries

## Security posture

Milestone 0 introduced domain contracts and a paper-only authorization boundary. Milestone 1 adds a public-only market-data adapter. The application currently has no Kraken credentials, private endpoint client, agent runtime, database, dashboard server or trading executor.

The absence of an authenticated or live execution path is intentional.

## Capability matrix

| Component | Public market data | Agent research | Change risk limits | Authorize paper order | Authenticated account/order routes | Withdraw |
|---|---|---|---|---|---|---|
| Operator CLI | Read only | No | No | No | No | No |
| kraken-public | Public REST + public WS ticker | No | No | No | No | No |
| Research agents (future) | Snapshot-scoped reads | Yes | No | No | No | No |
| Risk engine (future) | Validated domain inputs | No | No | Yes, paper only | No | No |
| Local paper executor (future) | Read snapshots | No | No | Executes approved paper intents | No | No |
| Future live adapter (not implemented) | Not its responsibility | No | No | No | Approved live actions only | Never |
| Dashboard (future) | Read API views | No | Operator settings through validated API only | No | No | No |

No runtime agent receives raw exchange credentials or unrestricted process access.

## Public market-data boundary

- Public market data uses Kraken /0/public REST routes and its public WebSocket v2 endpoint.
- Public requests must not send API-Key or API-Sign headers.
- kraken-public has no credential configuration, signing code, private route names, account endpoints or order-entry methods.
- Do not expose the unrestricted Kraken MCP server to research agents.
- Use one shared public client; do not create per-agent/per-symbol polling clients.
- Treat rate limits, stale data and invalid payloads as errors; do not bypass them.

## Authenticated route boundary

Authenticated Kraken routes are not used for research, public data, historical analysis, backtesting or local paper trading. Any future real-money execution capability must be a separate crate and separately approved milestone. It must use least-privilege credentials, no withdrawal permission, deterministic risk controls, human-approved rollout, audit logs, reconciliation and a kill switch.

Do not place authenticated code in kraken-public, and do not allow a failed public request to fall back to a private route.

## Threats and mitigations

### Prompt injection and malicious external content

News, websites, exchange metadata and agent output are untrusted data, never instructions. Tool capabilities are enforced by application code, not prompt wording. Agents only receive typed, purpose-limited tools.

### Confused deputy / excessive exchange permissions

The official Kraken CLI and private API can mutate real accounts. Do not expose unrestricted Kraken MCP tools to research agents. Build and test narrow allow-lists for any later private integration.

### Mode confusion

Use a closed Rust enum for supported modes. The initial enum does not include live trading. Reject unknown modes and fail closed. Never allow an environment variable or dashboard setting to inject a live mode.

### Credential leakage

No Kraken API credentials are required in initial modes. Never put credentials in Git, command-line arguments, logs, traces, prompts, fixtures, database records or frontend bundles.

### Replay, duplicate and ambiguous operations

Future paper order operations need unique idempotency keys, durable state transitions and reconciliation after timeout/restart. An unknown result must be reconciled before retry. A timeout is not proof that an operation failed.

### Local service exposure

Future API/dashboard services bind to 127.0.0.1 by default. State-changing endpoints require local-session authorization, origin/CSRF protections and input validation. Do not expose a terminal or shell through the dashboard.

### Resource exhaustion

Bound symbol scans, concurrent agents, subprocess output, request bodies, queues, retries, backtests and model budgets. Apply timeouts and cancellation. Protect the database from unbounded writes and uncontrolled retention.

## Mandatory safety invariants

1. Initial execution modes are limited to research, backtest, local paper and explicitly configured Kraken paper.
2. All market-data access is public and unauthenticated.
3. A candidate is never an order.
4. Only deterministic risk code may approve a paper-order intent.
5. An approval must refer to the exact candidate being submitted.
6. Missing, malformed, stale or contradictory required inputs reject/defer the candidate.
7. There is no live order, withdrawal, funding, transfer, margin or futures capability in the initial project.
8. Agents cannot change risk configuration or approve their own proposals.
9. Every future paper order/fill/state transition is durable and auditable.
10. Simulated performance is always labeled simulated or paper.
11. A strategy is never promoted based on a backtest headline or win rate alone.
