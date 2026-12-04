# Security boundaries

## Security posture

Milestone 0 introduced domain contracts and a paper-only authorization boundary. Milestone 1 adds a public-only market-data adapter. Milestone 4 adds snapshot-scoped research agents with provider adapters. The application still has no Kraken credentials, private endpoint client, database, dashboard server or trading executor.

The absence of an authenticated or live execution path is intentional.

## Capability matrix

| Component | Public market data | Agent research | Change risk limits | Authorize paper order | Authenticated account/order routes | Withdraw |
|---|---|---|---|---|---|---|
| Operator CLI | Read only | No | No | No | No | No |
| kraken-public | Public REST + public WS ticker | No | No | No | No | No |
| trading-agents (current scaffold) | No direct exchange access; caller supplies snapshot evidence | Research assessment only | No | No | No | No |
| Gemini provider adapter | No Kraken access; sends research prompt to Gemini API | Model completion only | No | No | No | No |
| llama.cpp provider adapter | Local loopback HTTP only | Model completion only | No | No | No | No |
| trading-paper risk engine | Validated snapshot and portfolio state | No | No | Creates crate-private paper authorization only | No | No |
| trading-paper ledger/executor | Caller-supplied snapshots and simulated liquidity | No | No | Executes only risk-authorized paper intents | No | No |
| Future live adapter (not implemented) | Not its responsibility | No | No | No | Approved live actions only | Never |
| Dashboard (future) | Read API views | No | Operator settings through validated API only | No | No | No |

The local paper journal is a bounded JSONL event log with process-local writer coordination; independent processes are not coordinated and the log is not tamper-evident. The paper session fails closed after a persistence error. No runtime agent receives Kraken credentials, unrestricted process access, arbitrary URL access or exchange tools. The Gemini provider key is held only by its provider adapter and is not part of agent input or output provenance.

## Public market-data boundary

- Public market data uses Kraken /0/public REST routes and its public WebSocket v2 endpoint.
- Public requests must not send API-Key or API-Sign headers.
- kraken-public has no credential configuration, signing code, private route names, account endpoints or order-entry methods.
- Do not expose the unrestricted Kraken MCP server to research agents.
- The research-agent crate declares no tools or function definitions. Gemini requests are stateless (`store: false`) and set `generation_config.tool_choice: none`; returned function/tool calls from either provider are rejected. Non-completed Interaction statuses are never accepted as valid assessments.
- The llama.cpp adapter accepts loopback URLs only and disables redirects/proxy environment routing. The Gemini adapter uses a fixed HTTPS endpoint, header-only API key and no redirects/proxy environment routing.
- Evidence and news summaries are untrusted data; only caller-provided IDs can be cited in a valid response.
- Use one shared public client; do not create per-agent/per-symbol polling clients.
- Treat rate limits, stale data and invalid payloads as errors; do not bypass them.

## Authenticated route boundary

Authenticated Kraken routes are not used for research, public data, historical analysis, backtesting or local paper trading. Any future real-money execution capability must be a separate crate and separately approved milestone. It must use least-privilege credentials, no withdrawal permission, deterministic risk controls, human-approved rollout, audit logs, reconciliation and a kill switch.

Do not place authenticated code in kraken-public, and do not allow a failed public request to fall back to a private route.

## Threats and mitigations

### Prompt injection and malicious external content

News, websites, exchange metadata and agent output are untrusted data, never instructions. Prompts explicitly frame evidence as quoted content; typed response validation enforces snapshot/evidence identity. No tool capabilities are supplied to agents, and any returned tool/function call is rejected by application code. Prompt wording alone is not treated as a security boundary.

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

## Kraken paper-workspace integration (Milestone 6)

The `kraken-paper` crate drives the official Kraken CLI's spot paper engine:
simulated money filled at live public prices, requiring no API key, no
account, and no credentials of any kind.

- The command surface is a closed enum (`PaperCommand`). It has no live-order,
  funding, withdrawal, earn, subaccount, or futures variant, so a live
  execution path is unrepresentable rather than merely discouraged. Tests
  assert every variant maps to a `paper` or `workspace` verb.
- The child environment is cleared and rebuilt from an explicit allow-list
  (PATH, HOME); the workspace is selected by argv, never inherited. No
  `KRAKEN_*` credential variable from the parent can leak in, and none is
  needed.
- Every successful response is rejected unless it carries `"mode":"paper"`. A
  missing, live, or unexpected mode value fails closed before any parsing.
- Before any mutation the adapter re-reads workspace status and refuses to
  proceed when the reported workspace differs from the configured one.
- Inputs (pair, volume, price, order id) are validated before spawn; argv is
  built as arrays and no shell is ever constructed.
- Output is bounded (4 MiB default) and checked before the child is reaped;
  commands run under a deadline, and an unfinished order-like command is
  treated as ambiguous rather than retried.
- The unrestricted Kraken MCP server is not used by this project.
- `desk kraken paper reconcile` compares the local paper journal with the
  Kraken paper workspace and reports balance and trade-count differences.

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
12. Agent output is descriptive research only; it cannot create a trade candidate, change risk/strategy settings, authorize orders or execute tools.
13. All research prompts are snapshot-bound and use only the evidence IDs supplied by the application.
14. Token/cost budgets are reserved before dispatch; transport/timeouts with unknown billing are visibly marked.
15. Future outcomes/labels used for agent evaluation must never be included in the agent prompt.
