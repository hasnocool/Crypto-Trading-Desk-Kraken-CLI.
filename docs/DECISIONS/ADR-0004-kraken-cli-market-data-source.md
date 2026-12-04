# ADR-0004: Official Kraken CLI as the market-data source

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

The product needs Kraken spot market data: pair metadata, tickers, OHLC, and order books. The options are to call Kraken's REST/WebSocket APIs directly with a Rust HTTP/WebSocket client, or to drive the official [Kraken CLI](https://github.com/krakenfx/kraken-cli) as a child process and consume its structured JSON output. The CLI is also the supported path for local paper workspaces and recorded/replayed sessions, which later milestones need.

Direct HTTP integration would duplicate authentication, endpoint versioning, and paper-workspace behavior that the CLI already owns, and would grow the dependency and supply-chain surface.

## Decision

The official Kraken CLI is the single exchange integration boundary. Public market reads go through a narrow, allow-listed adapter:

- Invoke the executable with `tokio::process::Command` argument arrays; never construct shell commands and never pass credentials as arguments.
- Consume the CLI's structured JSON output only; never parse human-facing tables.
- Parse output into versioned Rust response types kept separate from domain types.
- Apply timeouts, cancellation, bounded concurrency, and output-size limits; check exit status and the CLI's stable error category instead of inferring behavior from message text.
- Treat post-order-like timeouts as ambiguous until reconciled; never blindly retry.
- Record the CLI name and version used for every dataset, snapshot, adapter run, and experiment so results are reproducible.
- Keep a documented supported-version range in `docs/COMPATIBILITY.md`, detect version drift, and run adapter contract tests against a fake executable plus recorded fixtures before any upgrade.

The unrestricted Kraken MCP server is not exposed to research agents.

## Consequences

Positive:
- No exchange authentication, endpoint, or paper-workspace reimplementation.
- One auditable process boundary with an explicit environment allow-list.
- Recorded CLI versions make backtests and paper runs reproducible.

Trade-offs:
- Adds a child-process dependency and a version-compatibility obligation.
- JSON response types must track upstream CLI changes; contract tests must run before upgrades.
- Process invocation adds latency and failure modes (spawn limits, timeouts) the adapter must bound.

## Revisit when

The upstream CLI changes its command contract in a breaking way, or a requirement cannot be met within the allow-listed command surface.