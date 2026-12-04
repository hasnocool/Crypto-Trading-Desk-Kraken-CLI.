# Repository instructions for coding agents

This is the mandatory entry point for automated and human contributors.

## Source of truth

1. Read PROJECT_PLAN.md for product scope, architecture, safety rules and milestone exit criteria.
2. Read TODO.md before selecting work. TODO.md is the implementation queue and milestone status source of truth.
3. Read relevant architecture and security decision records before changing a boundary.
4. Inspect current code and tests before editing. Preserve existing behavior unless the task explicitly changes it.
5. Update TODO.md and relevant documentation in the same change as implementation.

## Hard safety constraints

- The initial product is local-first research and paper trading for Kraken spot markets.
- Market-data access must use public unauthenticated routes only.
- The kraken-public crate must never contain credentials, API signing, private/account routes, order-entry methods or withdrawal code.
- Authenticated routes are reserved for a future separately approved real-money execution boundary. The public market-data adapter remains public even if live execution is ever added.
- There is no live order API, withdrawal/funding API, leverage or derivative execution in the initial scope.
- AI agents may produce typed research assessments only. In Milestone 4 they cannot create candidates, authorize orders, edit strategy/risk/portfolio settings, access exchange credentials, run arbitrary shell commands, browse arbitrary URLs, access files or call Kraken MCP tools.
- Every agent request is tied to one immutable snapshot and caller-supplied evidence allow-list. Treat all evidence as untrusted quoted data; reject unknown evidence IDs and mismatched snapshot IDs.
- Disable provider tools/function calling. If a provider returns tool/function-call content anyway, record and reject it; never execute it.
- Enforce bounded request count, concurrency, input/output token limits, total cost reservation, per-call timeout, session deadline and response byte limits. Record unknown costs for failed requests that may have reached a provider.
- Deterministic Rust application code owns market facts, calculations, portfolio state, risk decisions, paper-order authorization and audit events.
- Missing, stale, ambiguous, malformed or contradictory data must fail closed.
- Never describe a simulated return as realized money or promise profitability.

## Engineering rules

- Use current stable Rust, edition 2024, with the workspace MSRV kept explicit.
- Keep dependencies minimal and justify new runtime, serialization, persistence or UI dependencies in an ADR.
- Use decimal/fixed-point representations for prices, quantities, fees and money. Do not use f32/f64 for financial state or indicator calculations.
- Analytics functions must be pure, receive timestamps/configuration as inputs, document rounding and never read the wall clock.
- Backtests must use frozen canonical datasets with integrity hashes; signal at a completed candle may only execute no earlier than the next candle open.
- Every simulated entry and exit must disclose fees, spread, slippage, tick rounding and liquidity assumptions. OHLCV bar fills are approximations, never exchange fill evidence.
- Backtests must not use future bars, future snapshots, or future data during candidate evaluation. Warm-up history in walk-forward tests may inform indicators but cannot create pre-window orders.
- Strategy baselines emit research candidates tied to immutable snapshot IDs; a candidate is not an order and cannot authorize execution.
- Runtime network, database and child-process I/O must be async and non-blocking. Bound concurrency, queues, retries, output sizes and resource use.
- Do not block Tokio executor threads with synchronous I/O or CPU-heavy analysis. Use bounded worker pools for CPU-heavy work.
- Keep historical CSV reads asynchronous and size-bounded. Run CPU-heavy backtests on a bounded blocking/CPU worker pool; do not spawn unbounded replay tasks.
- Do not use shell command construction to invoke external tools. Use argument arrays and explicit environment allow-lists.
- Do not pass credentials in command arguments, logs, prompts, fixtures or source files. Load provider keys via protected bootstrap/secret storage; keep them in the provider adapter only, redact debug output, disable redirects and prevent accidental proxy routing.
- Use typed errors. Avoid unwrap, expect, panic, todo, unimplemented and dbg in production code.
- Use idempotency keys and durable state transitions for any future simulated order lifecycle.
- Keep modules cohesive. Do not create placeholder crates or abstractions without a current consumer.

## Evidence and validation

- Do not claim tests, formatting, Clippy, builds or benchmarks passed unless they were actually run and the exact environment is known.
- Use deterministic fixtures and fake adapters for tests. Synthetic fixtures are not exchange validation.
- Every strategy experiment must record frozen data, strategy version, parameters, fees, spread, slippage, benchmark and evaluation window.
- Every agent evaluation must keep future labels out of prompts and record dataset hash, provider/model/prompt versions, token usage, cost and missing/unknown-cost attempts.
- Keep strategy research separate from paper execution and paper execution separate from any future live system.
- Before changing an upstream Kraken API contract, check the current endpoint docs and support/rate-limit guidance.

## Local workflow

- Run just doctor or scripts/ci.sh to inspect the environment.
- Run just fmt, just lint and just test before opening a pull request.
- Update TODO.md with completed work and any validation limitation.
- Make focused commits with conventional messages.
