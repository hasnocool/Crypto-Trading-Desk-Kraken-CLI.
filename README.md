# Kraken AI Trading Desk

A local-first, Rust-based cryptocurrency research and paper-trading workstation built around Kraken's public market-data API and a coordinated team of specialist AI research agents.

**Project status:** Milestones 1–5 implementation scaffolds are committed on stacked feature branches (Draft PRs #2–#6). Rust compilation, tests, lockfile regeneration, live Kraken verification, provider contract tests and paper-engine failure-mode tests remain pending.

## Start here

- Project scope and roadmap: PROJECT_PLAN.md
- Architecture baseline: docs/ARCHITECTURE.md
- Security boundaries: docs/SECURITY.md
- Kraken public API integration: docs/KRAKEN_PUBLIC_API.md
- Milestone queue: TODO.md
- Coding-agent instructions: AGENTS.md

## Milestone 2 — deterministic analytics

Implementation branch: `feat/milestone-2-deterministic-analytics` · [Draft PR #3](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/3)

The workspace includes:

- trading-analytics: exact-decimal SMA, EMA, Wilder RSI, MACD, Wilder ATR, rolling VWAP, rolling return volatility and Bollinger bands.
- trading-strategy: versioned trend-following, mean-reversion, breakout and no-trade baselines.
- `desk market analyze BTC/USD 60`: reads a public ticker plus completed public OHLC candles and prints research-only signals/candidates.

Indicator calculations use an explicit 12-decimal output scale and half-away-from-zero rounding. Candidate outputs preserve the input snapshot ID and cannot authorize or submit orders. Baseline rules are research controls, not optimized strategies.

See docs/STRATEGY_BASELINES.md for formulas, thresholds, output contracts and limitations.

## Public market data — no API key

The kraken-public crate calls only Kraken public Spot REST endpoints under /0/public and the public WebSocket v2 ticker feed. It has no credential types, API signing, account routes, private WebSocket subscriptions, or order-entry methods.

Current CLI commands:

- desk market instruments
- desk market pairs
- desk market ticker XBTUSD
- desk market ohlc XBTUSD 60
- desk market depth XBTUSD 10
- desk market analyze BTC/USD 60

The REST client uses a shared 1.1-second request cadence per client, a 12-second timeout, an 8 MiB response limit, typed rate-limit errors, and exact decimal parsing. Clone one shared client across app tasks so those tasks share the same limiter; do not create one client per symbol or agent.

The public v2 instrument channel supplies the authoritative supported-pair list. The CLI command desk market instruments reads this list without authentication.

The WebSocket ticker stream uses Kraken's public v2 endpoint and needs no API key. It preserves Kraken's RFC3339 source timestamp, applies a 12-second connection timeout, and sends the documented application-level WebSocket v2 JSON ping every 45 seconds as a proactive connection-health check. The application layer owns reconnect/resubscribe with bounded backoff and must wait for a fresh snapshot after reconnect.

## Authenticated routes

Authenticated Kraken routes are not used for research, public market data, backtesting, or local paper trading. A future real-money execution feature must be separate, explicitly reviewed, and limited to the private account/order actions actually required. The public market-data crate remains unauthenticated in every operating mode.

## Workspace

- trading-domain — exact decimal primitives and typed domain contracts.
- kraken-public — unauthenticated Kraken Spot REST and public WebSocket market data.
- trading-analytics — exact-decimal OHLCV indicators.
- trading-strategy — deterministic research-only baseline strategies.
- trading-backtest — frozen datasets and historical replay.
- trading-agents — provider-neutral specialist research and frozen evaluation.
- trading-paper — deterministic risk gate, local paper ledger, simulated fills and async JSONL recovery journal.
- desk-cli — local operator commands.

## Milestone 3 — historical backtesting and replay

Implementation branch: `feat/milestone-3-backtesting-replay` · [Draft PR #4](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/4)

The new `trading-backtest` crate freezes strict OHLCV CSV datasets with canonical SHA-256 manifests, validates candle continuity, and runs deterministic replay. Candidates are generated only from completed bars and can enter only at the next bar's open. The simulator models explicit fees, half-spread, slippage, instrument tick size, candle-volume participation, partial fills, pending exits and conservative stop-first handling when OHLC bars touch both risk levels.

It includes chronological splits, expanding-history walk-forward windows, bounded parameter sensitivity, a buy-and-hold control, drawdown/return metrics and stable report exports. OHLC volume participation is only a coarse liquidity cap; candle data cannot prove queue position or exact intrabar fills. See docs/BACKTESTING.md.

The new local-only command is:

```text
desk backtest <csv> <BASE/QUOTE> <interval-ms> <strategy> <tick-size> <fee-bps> <half-spread-bps> <slippage-bps> <participation-bps> [position-notional] [starting-cash] [report-path]
```

M1–M5 remain unverified until Rust checks and evidence gates are run. Durable agent storage, agent UI/report visualization, database and dashboard have not been implemented. Local paper execution is simulated only; live trading is not implemented.

## Milestone 4 — specialist research agents

Implementation branch: `feat/milestone-4-specialist-research-agents` · [Draft PR #5](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/5).

The new `trading-agents` crate adds typed snapshot-scoped specialist roles, strict JSON output validation, allow-listed evidence references, bounded async orchestration, per-call/session timeouts, token/cost preflight, provider/model/prompt provenance and frozen research-set evaluation.

Providers currently include Gemini's Interactions API (`store: false`) and a loopback-only llama.cpp OpenAI-compatible endpoint. No model tools are supplied or executed. A returned function/tool call is rejected. A specialist cannot create a trade candidate, modify strategy/risk settings, approve an order, or access Kraken account routes. Failed requests with unknown provider billing are counted separately rather than silently reported as zero cost.

Frozen evaluation keeps future-return labels out of model prompts and reports directional accuracy, coverage, confidence gap and confusion matrices. It is a research tool, not a strategy-promotion or profitability guarantee. See docs/AGENT_RUNTIME.md and ADR-0005.

## Local development

Install the stable Rust toolchain requested by rust-toolchain.toml, then run:

- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace
- scripts/ci.sh

The Cargo.lock needs to be refreshed by Cargo after dependency resolution. Do not claim checks passed until run on a Rust-enabled machine.

## References

- Kraken public REST examples: https://support.kraken.com/articles/360000919986-public-endpoint-examples-you-can-try-them-directly-in-a-web-browser-
- Kraken API rate limits: https://support.kraken.com/ca/articles/206548367-what-are-the-api-rate-limits-
- Kraken WebSocket API FAQ: https://support.kraken.com/articles/360022326871-kraken-websocket-api-frequently-asked-questions
- Kraken downloadable OHLCVT history: https://support.kraken.com/articles/360047124832-downloadable-historical-ohlcvt-open-high-low-volume-trades-data

Upstream contracts can change. Verify Kraken's current endpoint docs and limits before changing this adapter.


## Local paper trading

The `trading-paper` crate provides deterministic risk checks, a local-only Spot paper ledger, simulated fills and a bounded asynchronous JSONL journal. It has no Kraken private API or live-order capability. See [docs/PAPER_TRADING.md](docs/PAPER_TRADING.md).

## Milestone 5 — local paper portfolio and deterministic risk

Implementation branch: `feat/milestone-5-paper-portfolio-risk` · [Draft PR #6](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/6).

The `trading-paper` crate adds exact-decimal risk sizing, an authorization capability created only by its deterministic risk engine, long-only simulated Spot orders, partial fills, stop/target exits, a schema-versioned event ledger, and an async JSONL journal. The CLI supports paper journal init/status/pause/resume/kill. Candidate submission and market-tick processing are exposed as Rust APIs; dashboard/API work remains deferred. See [docs/PAPER_TRADING.md](docs/PAPER_TRADING.md).

No Rust build, test or Clippy success is claimed. Cargo.lock must be regenerated on a Rust-enabled host before verification.

## Live Kraken spot paper trading

`desk kraken paper` drives the official Kraken CLI's paper engine: simulated
money at live public prices, no API key and no account required.

```sh
# Requires the Kraken CLI on PATH (verified with 0.5.1; see docs/COMPATIBILITY.md)
cargo run -p desk-cli -- kraken paper init desk-live-1       # create a funded paper workspace
cargo run -p desk-cli -- kraken paper buy desk-live-1 BTCUSD 0.001   # market buy at the live price
cargo run -p desk-cli -- kraken paper sell desk-live-1 BTCUSD 0.0005 --type limit --price 60000  # resting limit
cargo run -p desk-cli -- kraken paper status desk-live-1
cargo run -p desk-cli -- kraken paper balance desk-live-1
cargo run -p desk-cli -- kraken paper orders desk-live-1
cargo run -p desk-cli -- kraken paper history desk-live-1
cargo run -p desk-cli -- kraken paper cancel PAPER-00003
cargo run -p desk-cli -- kraken paper reconcile desk-live-1 ./journal.jsonl  # local vs workspace
```

Safety: the adapter's command enum has no live-order variant, every response
must carry `"mode":"paper"` or the operation fails closed, and the workspace
identity is verified before each mutation. The local simulation
(`desk paper ...`) is a separate engine and unaffected.

## Local API and dashboard

- `desk serve <journal-path> [bind-address] [port]` serves the read-only local
  JSON API on 127.0.0.1:8488 by default (wider binds are rejected).
- `apps/desk-dashboard` is the React/TypeScript/Vite client; run `npm install`
  and `npm run dev` with the API running, or `npm run build` for a static
  bundle. See ADR-0006 and ADR-0009 for the boundary decisions.
