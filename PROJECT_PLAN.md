# Kraken AI Trading Desk — Project Plan

**Repository:** `hasnocool/Crypto-Trading-Desk-Kraken-CLI.`  
**Plan date:** 2026-12-04  
**Implementation branch:** `feat/milestone-4-specialist-research-agents`  
**Review:** [Milestone 0 Draft PR #1](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/1) · [Milestone 1 Draft PR #2](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/2) · [Milestone 2 Draft PR #3](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/3) · [Milestone 3 Draft PR #4](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/4) · [Milestone 4 Draft PR #5](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/5)  
**Status:** Milestones 1–3 and Milestone 4 specialist-agent scaffolds committed on stacked branches; Rust checks, lockfile generation, live Kraken verification and provider contract tests pending  
**Initial release target:** Local-first, single-user, Kraken spot-market research and paper trading

> This document defines the proposed product, architecture, safety model, delivery milestones, and evidence required before any strategy can be considered for further testing. It does not claim that AI can predict markets or produce profits. The system must earn trust through reproducible results after trading costs and risk controls.

---

## 1. Executive summary

Build a local-first cryptocurrency research and paper-trading desk that combines:

- A Rust application core for market data, portfolio state, strategy calculations, risk controls, paper execution, backtesting, persistence, and audit history.
- Kraken public Spot REST and public WebSocket APIs for all research and market-data access; no API key or account authentication is needed for these routes. The official Kraken CLI may be used later as an optional paper-workspace integration, not as the public-data authority.
- A coordinated team of specialist AI research agents inspired by the phased workflow in [Crypto Trading Desk](https://github.com/hugoguerrap/crypto-claude-desk), but implemented behind this project's own typed contracts and orchestration.
- A local browser dashboard for market monitoring, ranked trade candidates, simulated positions, strategy experiments, agent reports, and risk visibility.
- A measurable learning loop that compares forecasts with subsequent market outcomes and records what worked, what failed, and under which conditions.

The application is an **AI-assisted research and paper-trading system**, not an AI with unrestricted control of a brokerage account. AI agents may research, explain, challenge, and rank candidate setups. They cannot change risk limits, invent fills, bypass the risk engine, or place live orders.

The first release is deliberately limited to Kraken spot markets and simulated execution. Leverage, futures, margin, withdrawals, and unattended real-money trading are out of scope. Real-money execution, if ever considered, requires a separate design review and a separately approved milestone.

## 2. Product vision and measurable objectives

### Vision

Give one operator a practical trading research workstation that continuously turns market data into traceable, testable trade hypotheses, then measures those hypotheses against actual outcomes.

### Primary objectives

1. Identify and rank a small set of high-quality trade candidates from a configured Kraken spot-market universe.
2. Explain every candidate with timestamped market evidence, a defined holding horizon, an entry area, invalidation level, stop, targets, position-size calculation, and explicit reasons to reject it.
3. Prevent trades that violate deterministic portfolio and execution rules, regardless of what an LLM recommends.
4. Test strategies with historical replay and paper trading before considering any further deployment.
5. Track net results after fees, spread, slippage, missed fills, and other modeled execution costs.
6. Make model cost, latency, source freshness, signal disagreement, and system health visible in the dashboard.
7. Keep the system usable with more than one LLM provider and allow a local-model configuration for low-cost analysis and development.

### Success is not defined as

- A high win rate by itself.
- A profitable backtest with no out-of-sample validation.
- An AI agent's confidence score.
- A single profitable day or a screenshot of hypothetical gains.
- The number of agents, tools, or indicators.
- Increasing trade frequency or leverage to increase nominal returns.

The system succeeds when it produces reproducible, well-calibrated research and can demonstrate that a strategy has positive net expectancy under predefined out-of-sample and paper-trading tests without exceeding its risk limits.

## 3. Product boundaries and operating modes

### Initial operating modes

| Mode | Purpose | Credentials | Allowed actions |
|---|---|---|---|
| `research` | Read market data and generate analysis | None for public Kraken data | Read, calculate, report |
| `backtest` | Replay historical or recorded data | None | Simulated historical orders only |
| `paper` | Trade a virtual portfolio against current market data | None for local paper mode; no live-trading key | Simulated orders, fills, exits |
| `kraken-paper` | Optional integration test against a named Kraken paper workspace | None for paper commands | Explicit paper commands only |
| `live-trading` | **Not implemented in the initial project** | Would require a separately approved key and release | Disabled by default; separate design approval required |

The application must start in `research` or `paper` mode. It must fail closed if mode configuration is missing, invalid, or contradictory.

### Initial scope

- Kraken spot markets only.
- USD-quoted markets first, with quote currencies explicitly configured.
- A configurable watchlist; do not hard-code the system to a handful of assets.
- Public ticker, OHLC/candles, order-book, spread, volume, and pair metadata.
- Deterministic technical indicators and transparent rule-based strategy baselines.
- Multi-agent research and candidate ranking.
- Local paper portfolio, simulated order lifecycle, trade journal, and analytics.
- Historical backtesting, recorded-market replay, and forward paper-trading.
- Single-user local dashboard, CLI, configuration, logs, and database.

### Explicit non-goals for the initial release

- No live order placement, live order amendment, or live order cancellation.
- No withdrawals, deposits, funding, Earn, transfers, or subaccount operations.
- No margin, short selling, leverage, perpetuals, or dated futures.
- No DEX wallet connection, private-key storage, or on-chain signing.
- No autonomous strategy mutation or self-modifying production parameters.
- No guarantee of returns, personalized financial advice, or claims of optimal trades.
- No public multi-tenant hosted service.
- No unrestricted shell, terminal, or generic MCP access from an AI agent.

## 4. Users and core workflows

### Workflow A — First-time setup

1. Install the application and verify its checksums/signatures where available.
2. Verify Rust/application version, Kraken CLI version, supported operating system, database health, and dashboard port.
3. Start without exchange credentials.
4. Select or create a paper portfolio with virtual starting equity (initial default: USD 10,000, configurable).
5. Configure a watchlist, analysis timeframes, supported quote currencies, and data-refresh limits.
6. Run a connectivity and data-quality check.
7. Display the current mode prominently before allowing any trading simulation.

### Workflow B — Find and evaluate opportunities

1. The market-data service obtains a timestamped snapshot for each configured symbol.
2. The scanner filters out unsupported, illiquid, stale, or malformed markets.
3. Deterministic analytics calculate indicators and market-structure features.
4. Specialist agents independently review the same immutable snapshot and linked evidence.
5. The coordinator reconciles agreement, disagreement, missing evidence, and data-age differences.
6. The strategy engine creates structured candidate proposals.
7. The deterministic risk engine accepts, resizes, or rejects each proposal.
8. The dashboard shows ranked candidates, evidence, assumptions, risks, and rejection reasons.

### Workflow C — Execute a paper trade

1. A candidate must pass all data-quality, strategy, portfolio, and risk checks.
2. The portfolio manager creates a proposed order with a unique idempotency key.
3. The paper executor applies fees, spread, slippage, order rules, and partial-fill behavior.
4. Every state transition is persisted as an immutable event.
5. The dashboard updates cash, holdings, exposure, open risk, and realized/unrealized P&L.
6. Stop and target monitoring runs independently of the LLM.
7. The operator can pause trading or close a paper position manually.

### Workflow D — Learn from outcomes

1. Store each agent's original forecast, target, invalidation level, timeframe, and cited evidence at decision time.
2. When the forecast expires or a trade closes, evaluate it against timestamped market data.
3. Separate forecast quality from execution quality.
4. Record slippage, fees, missed fills, stop/target behavior, and outcome.
5. Group results by strategy version, setup, symbol, regime, timeframe, and agent.
6. Generate improvement hypotheses, but do not automatically alter a production strategy.
7. Require a new experiment and validation gate before promoting any parameter or model change.

## 5. System architecture

### Architectural principles

- Rust owns financial calculations, portfolio truth, risk decisions, order state, persistence, and audit events.
- AI models provide research and explanations; they are not the source of truth for prices, balances, fills, or risk calculations.
- All agent outputs are versioned, schema-validated, timestamped, and tied to immutable data snapshots.
- The application calls exchange integrations through narrow adapters. Agents do not receive raw exchange credentials or unrestricted exchange tools.
- The same strategy and risk interfaces must work with historical replay, local paper execution, and the Kraken paper adapter.
- All asynchronous I/O must be non-blocking, bounded, cancellable, and safe under concurrent tasks.

### Logical components

```text
┌───────────────────────────────────────────────────────────┐
│                    Browser Dashboard                      │
│ Overview · Markets · Candidates · Portfolio · Research    │
│ Backtests · Agent Reports · Risk · Audit · Settings        │
└──────────────────────────┬────────────────────────────────┘
                           │ HTTP API + WebSocket/SSE
┌──────────────────────────▼────────────────────────────────┐
│                 Rust Application Service                  │
│ Auth/local session · API · Scheduler · Event delivery     │
├───────────────────────────────────────────────────────────┤
│                    Domain / Application Core               │
│ Market snapshots · Strategies · Portfolio · Order state   │
│ Risk engine · Paper execution · Experiments · Audit        │
├──────────────────────────────┬────────────────────────────┤
│       Agent Orchestrator     │       Data / Persistence    │
│ Planner · Model router       │ SQLite WAL · event log      │
│ Typed tools · budgets        │ candles · trades · reports  │
│ Parallel research            │ migrations · snapshots      │
├──────────────────────────────┴────────────────────────────┤
│                       Adapters                            │
│ Kraken Public REST/WS · Future Live Adapter · LLM providers│
│ News providers · Historical data · Clock · Notifications   │
└───────────────────────────────────────────────────────────┘
```

### Proposed Rust workspace boundaries

These are logical crate boundaries, not a requirement to create every crate on day one.

| Crate / module | Responsibility |
|---|---|
| `trading-domain` | Decimal types, identifiers, market models, portfolio entities, order and event types |
| `market-data` | Snapshot normalization, freshness, symbol metadata, candle and order-book interfaces |
| `kraken-public` | Unauthenticated async Kraken Spot REST and public WebSocket market-data client |
| `kraken-live` (future, not implemented) | Separate authenticated live account/order adapter; only for separately approved real-money trading |
| `analytics` | Deterministic indicators, features, market regimes, correlation and liquidity calculations |
| `strategy` | Versioned rule-based strategies and structured trade proposals |
| `risk-engine` | Position sizing, exposure checks, circuit breakers, order validation and rejection reasons |
| `execution` | Order lifecycle abstraction and local paper executor |
| `backtest` | Event-driven simulation, historical replay, fee/slippage models, walk-forward experiments |
| `agent-orchestrator` | Agent tasks, model routing, parallelism limits, structured outputs and budget enforcement |
| `learning` | Forecast evaluation, setup statistics, calibration and experiment recommendations |
| `storage` | Async persistence, migrations, append-only events, queries and retention |
| `api` | Local HTTP API, WebSocket/SSE event stream and dashboard contracts |
| `app` / `cli` | Startup, configuration, operator commands, health checks and process lifecycle |

Do not create empty crates just to match this table. Extract a crate when ownership, testing, or dependency direction makes the boundary useful.

### Dashboard

Recommended initial frontend: React + TypeScript + Vite, served by the local Rust API. Keep all exchange and model credentials on the backend.

Dashboard sections:

1. **Overview:** paper equity, net P&L, daily drawdown, current exposure, open positions, active mode, market-data health, agent/model spend.
2. **Market explorer:** symbol search, candles, volume, spread, order book, volatility, correlation, and market-regime context.
3. **Opportunity scanner:** ranked candidates, score breakdown, strategy, timeframe, entry zone, stop, targets, expected costs, risk/reward, freshness, confidence calibration, and dissenting analysis.
4. **Candidate detail:** original snapshot, each agent's report, sources, indicator values, assumptions, risk calculation, decision trace, and rejection reasons.
5. **Portfolio:** cash, positions, realized/unrealized P&L, asset allocation, open risk, trade history, and equity curve.
6. **Risk monitor:** configured limits, current utilization, warnings, circuit-breaker state, stale-data blocks, and manual pause control.
7. **Backtesting lab:** strategy versions, datasets, train/validation/test windows, benchmark comparisons, cost assumptions, equity/drawdown curves, and exportable reports.
8. **Learning lab:** prediction accuracy, calibration, setup performance, agent disagreement, and post-trade evaluations.
9. **Audit log:** append-only sequence of market snapshots, proposals, approvals/rejections, simulated orders, fills, exits, and system actions.
10. **Settings:** watchlist, timeframe, paper capital, risk limits, data providers, model routing, budget limits, and retention.

The dashboard must label every metric as historical, simulated, paper, or live. A live view is available only in a separately approved real-money trading mode. Never present paper P&L as money earned.

## 6. Market-data and Kraken integration

All research, scanning, charts, backtesting inputs and local paper trading use Kraken's public, unauthenticated Spot market-data APIs directly. No account or API key is required.

Public REST base: https://api.kraken.com/0/public/

Public WebSocket v2: wss://ws.kraken.com/v2

The separate private REST and authenticated WebSocket routes are not used by the market-data adapter.

### Public REST surface

| Operation | Endpoint | Data |
|---|---|---|
| Pair catalogue | GET /AssetPairs | REST/WS pair names, base/quote, precision, status and venue constraints |
| Ticker | GET /Ticker | Bid, ask, last, volume, high/low and open |
| OHLC | GET /OHLC | Candlestick intervals and pagination cursor |
| Order book | GET /Depth | Public bid/ask levels |

The Rust crate kraken-public implements these calls with async reqwest, exact decimal decoding, a shared per-client request limiter, request timeout, bounded response size and typed API/rate-limit errors. It has no credential type, signing code, private/account endpoint or order-entry method.

### Pair names and catalogue

Kraken REST aliases and WebSocket symbols differ. Use AssetPairs for REST pair_key, altname and the documented WebSocket symbol alias in wsname. Kraken's public WebSocket v2 instrument channel provides current active/tradeable pair reference data and the exact supported v2 symbols. The public adapter reads the instrument channel to enumerate and validate v2 symbols. The CLI accepts BTC/USD and maps it to the legacy REST XBTUSD alias.

### Public REST rate limits

Kraken documents public REST limits as IP-based, with Trades and OHLC additionally pair-scoped. Its support guidance says one request per second or less should remain within normal limits. The client defaults to 1.1 seconds between REST requests and holds the shared permit through request initiation to prevent delayed-task bursts. The application must share one client instance across tasks and use WebSocket for ongoing updates rather than creating a REST polling loop for every market.

Treat HTTP 429 and Kraken rate-limit error payloads as typed errors. Apply bounded backoff at the application scheduler; never retry rapidly.

### OHLC history limitation

The public OHLC endpoint returns at most 720 candles, and its final row is the current, not-yet-finalized interval. The parser marks that final row so backtesting can exclude it. Longer history should use Kraken's downloadable OHLCVT files or build candles from public Trades data; those ingestion paths are future work.

### Public WebSocket v2 ticker

The public WebSocket stream subscribes to ticker snapshots and best-bid/offer updates using the v2 ticker channel. The connection is unauthenticated. The typed stream limits one subscription to 50 symbols; the application layer owns reconnect, resubscribe, cancellation and freshness handling.

On disconnect, reconnect with bounded exponential backoff and jitter, resubscribe and require a new snapshot before treating local stream state as complete. Heartbeats and subscription acknowledgements are not ticker updates. A quiet symbol is not automatically a disconnected feed.

### Authenticated routes are only for future live trading

Do not use authenticated routes for research, market data, charts, backtests or either local/Kraken paper trading. If a real-money live-trading milestone is approved later, it may introduce a separate kraken-live crate for only the private account/order operations needed to execute real orders. That crate must have least-privilege credentials, no withdrawal permission, operator approval, deterministic risk authorization, per-order limits, audit and reconciliation.

The public market-data client remains public and keyless even when a live adapter exists. There must be no fallback from a failed public data request to a private endpoint.

### Normalized market data

Normalize market observations into typed domain snapshots containing venue, canonical instrument, source pair, observed/received timestamps, bid/ask/last/volume, snapshot ID and quality flags. REST ticker lacks an independent event timestamp, so its local receive time must not be misrepresented as an exchange event time. Validate freshness in the application service before strategy use.

Use decimal arithmetic for financial values. Market observations are not guarantees of executable prices; spread, fees, slippage and market impact are later strategy/execution concerns.

## 7. Specialist AI research team

Use a small team with explicit responsibilities. Do not add agents because a larger agent count looks impressive.

| Agent | Responsibility | Must produce |
|---|---|---|
| Market Scout | Scan configured markets, liquidity, volume, volatility, and broad regime | Candidate universe and timestamped market facts |
| Technical Analyst | Interpret deterministic indicators, trend, momentum, support/resistance, and patterns | Structured technical report with supporting values |
| Microstructure Analyst | Evaluate spread, depth, order-book imbalance, and estimated market impact | Liquidity and execution-quality report |
| News / Context Analyst | Review timestamped public news and macro/event context | Sourced events, relevance, freshness, and uncertainty |
| Strategy Researcher | Compare candidate setups against versioned strategy definitions and historical evidence | Candidate thesis, invalidation, timeframe, and evidence |
| Risk Reviewer | Independently challenge the thesis and identify portfolio/execution risks | Risk objections, missing assumptions, and failure scenarios |
| Portfolio Coordinator | Reconcile reports and rank/accept/wait/reject candidate proposals | One typed decision proposal with dissent recorded |
| Learning Evaluator | Compare forecast and trade outcomes after the fact | Outcome evaluation and experiment hypotheses |

The first implementation can combine Market Scout and Microstructure Analyst, or Strategy Researcher and Portfolio Coordinator, if model cost or complexity is too high. Keep the contracts separate so responsibilities can be split later.

### Agent execution rules

- Parallelize independent research agents on the same immutable market snapshot.
- Run risk review after initial research; run portfolio coordination only after required inputs are available.
- Use a configurable model router. Cheap/fast models can handle scanning and extraction; stronger models are reserved for synthesis and difficult review; local models are supported where appropriate.
- Set hard budgets for token usage, calls per analysis, wall-clock time, retries, and maximum concurrent agents.
- Give each agent only the tools and data needed for its role.
- Require JSON-schema-validated responses. Reject malformed, incomplete, stale, or unsupported outputs.
- Require citations or source IDs for external factual claims.
- Preserve disagreement instead of forcing artificial consensus.
- Store model/provider/model-version, prompt version, tool inputs, snapshot IDs, latency, token usage, and cost for every run.
- Treat natural-language confidence as a qualitative field until calibrated against historical outcomes.
- On provider outage or invalid response, mark analysis incomplete. Never interpret missing agent output as approval.

### Typed candidate contract

Every candidate proposal should include at least:

- `candidate_id`, `created_at`, `symbol`, `venue`, `strategy_id`, `strategy_version`.
- `market_snapshot_id`, source timestamps, and data-quality status.
- Side, setup type, timeframe, expected holding horizon, and expiry time.
- Entry type and entry range; invalidation level; stop level; one or more targets.
- Expected spread, fee, slippage, and estimated total round-trip cost.
- Gross and net risk/reward estimate, with calculation inputs.
- Proposed quantity and notional before and after deterministic risk sizing.
- Thesis, supporting evidence IDs, counter-evidence, assumptions, and uncertainty.
- Agent report IDs, agent disagreement, model provenance, and output schema version.
- Risk decision: `accept`, `resize`, `reject`, or `defer`, plus machine-readable reasons.
- Execution mode, which must be `paper` for the initial release.

An AI-generated candidate is a hypothesis, not an instruction to trade.

## 8. Strategy and analytics engine

### Deterministic calculations

Indicators used for entry, exit, sizing, and backtest decisions must be calculated in the Rust analytics/strategy layer, not copied from an LLM response. Initial feature set:

- Returns and log returns across configured horizons.
- EMA/SMA, RSI, MACD, Bollinger Bands, ATR, ADX, VWAP, OBV, and volume ratios.
- Realized volatility, drawdown, rolling correlations, and trend/regime classification.
- Spread, order-book imbalance, depth within configurable bands, and estimated market impact.
- Support/resistance and pattern features only where a deterministic definition and test exist.

Every feature must document its formula, input window, warm-up behavior, missing-data handling, and timestamp alignment.

### Initial strategy baselines

Start with a small, interpretable set:

1. Trend-following baseline.
2. Mean-reversion baseline with explicit volatility and regime filters.
3. Breakout / range expansion baseline.
4. No-trade baseline, used as a control.

Each strategy has a stable ID and immutable version. Parameters, entry/exit logic, assets, timeframes, and intended market regimes are stored with the experiment.

### AI's permitted role

AI may explain evidence, identify context, compare hypotheses, and propose new experiments. AI may not:

- Change an active strategy's parameters directly.
- Change risk limits or bypass rejection rules.
- Generate a price or fill fact that is not present in data.
- Claim a backtest result that the experiment engine did not calculate.
- Convert an uncalibrated confidence score into a probability of profit.

Any proposed change becomes a new strategy version and must pass the same offline and paper gates as any other change.

## 9. Portfolio, risk, and execution controls

### Risk engine is deterministic and authoritative

The risk engine runs inside the Rust application core, independently of the LLM and dashboard. It is the only component allowed to authorize a paper order.

Suggested **initial simulation defaults** (not trading advice and not claims of optimal risk):

| Control | Initial paper default |
|---|---:|
| Maximum planned loss per trade | 0.25% of paper equity |
| Maximum combined open risk | 1.00% of paper equity |
| Daily loss circuit breaker | 1.50% of start-of-day paper equity |
| Maximum notional in one asset | 20% of paper equity |
| Maximum simultaneous positions | 3 |
| Spot-only / no leverage | Enforced |
| Averaging down | Disabled |
| Stop/invalidation required | Enforced |

All limits must be configurable by the operator, versioned, persisted, and visible in the dashboard. Lowering or raising a limit must produce an audit event. The LLM cannot edit these values.

### Required pre-trade checks

- Application mode is explicitly `paper` or `kraken-paper`.
- Symbol is supported, enabled, and meets minimum market-quality rules.
- Market snapshot is fresh enough for the strategy timeframe.
- Quote, spread, depth, and OHLCV data pass validation.
- Entry, stop, target, and maximum loss are mathematically valid.
- Quantity respects lot size, precision, minimum volume, and minimum cost.
- Position size is derived from a fixed risk budget and stop distance.
- Asset concentration, total exposure, open risk, and position-count limits pass.
- Expected costs are included in net risk/reward.
- Circuit breaker and manual pause are inactive.
- Candidate has not expired or already been executed.
- A unique idempotency key has not been used by another order.

Any missing or uncertain required input means reject/defer, not guess.

### Position sizing

Use decimal arithmetic and a documented formula. For a spot long proposal:

`risk_budget = paper_equity × max_risk_fraction`

`raw_quantity = risk_budget / abs(entry_price − stop_price)`

Then round down to venue quantity precision and apply minimum-size, maximum-notional, available-cash, and concentration limits. Recompute planned loss and costs after rounding. Reject if the final order still exceeds any limit.

### Circuit breakers and operator controls

- Global `PAUSE` prevents new entries immediately.
- Existing simulated stops/targets continue to be monitored by the deterministic execution service.
- `KILL` prevents new orders and cancels pending paper orders; it does not invent a fill or delete trade history.
- Daily drawdown, data staleness, repeated execution errors, unknown order state, clock drift, and persistence failure can automatically pause new entries.
- Every pause/resume/limit change is audited with timestamp and reason.
- Restart must restore safe state; it must never resume entries by assuming the previous process ended cleanly.

### Paper execution fidelity

The local paper simulator must model:

- Maker/taker fees from a versioned fee schedule.
- Bid/ask spread and configurable slippage based on liquidity/depth.
- Limit orders, marketable limits, time-in-force, partial fills, and unfilled orders.
- Minimum order sizes, tick sizes, quantity precision, and quote-currency constraints.
- Stop/target trigger rules and gap-through behavior.
- Fees on entry and exit; realized and unrealized P&L.
- Latency and missed-fill assumptions for replay/backtest modes.
- Idempotency and reconciliation after process restart.

Do not assume every order fills at the candle close or at the theoretical signal price.

## 10. Backtesting, replay, and validation

### Research pipeline

1. Acquire historical candles and, where available, recorded trades/order-book data.
2. Validate timestamp ordering, gaps, duplicates, symbol mapping, and source completeness.
3. Freeze the dataset, its source, retrieval time, schema version, and content hash.
4. Define the hypothesis, strategy version, symbols, timeframe, parameter space, and pass criteria before running the experiment.
5. Split data chronologically into development, validation, and untouched test windows.
6. Use event-driven simulation with realistic fees, spread, slippage, fill rules, and position constraints.
7. Run walk-forward evaluation and parameter sensitivity checks.
8. Compare with buy-and-hold and simple rule-based baselines over identical periods.
9. Use bootstrap or other uncertainty analysis where sample size supports it.
10. Publish a reproducible report and retain the exact experiment configuration.

### Leakage and overfitting protections

- No future candle, future news, or revised data can appear in a decision snapshot.
- Indicators use only data available at the decision timestamp.
- Avoid random train/test splits for time-series strategy evaluation.
- Keep final test windows untouched until strategy rules are frozen.
- Record every attempted parameter set to expose repeated-testing bias.
- Include delisted/unsupported-symbol and survivorship limitations where relevant.
- Test performance under worse-than-observed spread, fees, latency, and slippage.
- Do not select a strategy solely by the best backtest return.

### Required evaluation metrics

- Net return and net expectancy after costs.
- Win rate and average win/loss, reported together.
- Profit factor and trade count.
- Maximum drawdown, duration of drawdown, and recovery time.
- Sharpe and Sortino with clearly stated sampling assumptions.
- Calmar ratio where the observation window supports it.
- Exposure, turnover, holding time, and capital utilization.
- Fee, spread, slippage, and unfilled-order contribution.
- Benchmark-relative return and risk-adjusted performance.
- Results segmented by asset, timeframe, market regime, and strategy version.

### Promotion gates

A strategy moves through evidence gates; passing a backtest alone is insufficient.

**Gate 1 — Unit and deterministic replay**

- Numerical and order-state tests pass.
- Same dataset/configuration produces the same results.
- No look-ahead or impossible fills are found in audit.
- Risk constraints are never breached in generated orders.

**Gate 2 — Out-of-sample research**

- Positive net expectancy after modeled costs on untouched chronological data.
- Drawdown and concentration remain within predeclared limits.
- Performance is not dependent on one asset, one short interval, or one parameter value.
- Results are compared against buy-and-hold and simple baselines.
- Sensitivity tests show the strategy does not collapse under modest cost/parameter changes.

**Gate 3 — Forward paper trading**

- At least 90 calendar days of forward paper data and at least 100 closed trades, extending the observation period if the strategy has not generated enough trades.
- Positive net expectancy after actual modeled paper costs.
- No risk-control violations, unexplained order states, or missing audit events.
- Paper outcomes are reconciled against independent market data.
- Results are compared with the same-period benchmark and reviewed for regime concentration.

**Gate 4 — Release review**

- Reproducible reports, known limitations, and a complete operational runbook.
- Security review of credentials, local API, process permissions, and logs.
- Human approval of the exact strategy version and execution mode.
- The initial release remains paper-only even after these gates pass.

These are minimum evidence gates, not guarantees. A strategy that fails a gate is rejected, revised as a new experiment, or left in research mode.

## 11. Learning and model evaluation

The learning system tracks both **forecast quality** and **trading-system quality**:

- Directional and level forecasts by horizon.
- Target/stop reachability and time-to-event.
- Confidence calibration by agent, setup, asset, regime, and timeframe.
- Candidate acceptance/rejection and reasons.
- Gross versus net outcome, execution slippage, and fees.
- Strategy version, prompt version, model/provider version, and data provenance.
- Agent agreement/disagreement and whether dissent identified a real risk.

Post-trade reports must distinguish:

1. Correct thesis, poor execution.
2. Incorrect thesis, acceptable execution.
3. Correct direction but poor risk/reward.
4. Good candidate rejected by conservative rules.
5. Invalid result caused by missing, stale, or corrupted data.
6. Inconclusive result due to overlapping market events or insufficient observations.

The learning agent may suggest a new hypothesis, feature, or strategy version. It must not silently edit the active strategy or risk configuration. Model/prompt changes are evaluated as experiments because they can change behavior even when the strategy code is unchanged.

## 12. Data model and persistence

Start with a local SQLite database in WAL mode and a migration system. Keep a repository boundary so PostgreSQL can be introduced later if multi-user or higher write throughput becomes necessary.

Core tables / aggregates:

- `venues`, `instruments`, `watchlists`
- `market_snapshots`, `candles`, `orderbook_snapshots`, `data_quality_events`
- `indicator_snapshots`, `market_regimes`
- `strategies`, `strategy_versions`, `experiments`, `experiment_results`
- `agent_runs`, `agent_reports`, `model_usage`, `source_evidence`
- `trade_candidates`, `risk_decisions`
- `portfolios`, `cash_balances`, `positions`
- `orders`, `fills`, `trades`, `fee_records`
- `forecasts`, `forecast_evaluations`, `patterns`
- `audit_events`, `system_health`, `configuration_versions`

Financial state must be recoverable from persisted events and reconciled snapshots. Do not rely on mutable in-memory state as the only record of an order, fill, balance, risk decision, or strategy version.

Use explicit migrations, database transactions for state transitions, unique constraints for idempotency, and append-only audit records. Store timestamps in UTC; display the operator's local timezone only at the UI boundary.

## 13. API, CLI, and dashboard contracts

### Local API

Expose typed endpoints for:

- Health and readiness.
- Runtime mode and configuration summary (never secrets).
- Watchlists and market snapshots.
- Candidate list/detail and decision traces.
- Portfolio, positions, orders, fills, and trade history.
- Risk status, pause/resume, and circuit-breaker state.
- Backtest/experiment creation and report retrieval.
- Agent runs, reports, model usage, and learning summaries.
- Audit history and event streaming.

Use WebSocket or server-sent events for incremental dashboard updates. All state-changing endpoints must require local-session authorization and CSRF/origin protections.

### CLI

Provide operator-friendly commands such as:

- `desk doctor` — verify dependencies, versions, data access, and DB.
- `desk mode` — show current mode and safety interlocks.
- `desk scan` — run a bounded market scan.
- `desk analyze BTC/USD` — analyze a symbol with a specified timeframe.
- `desk candidates` — list ranked proposals and rejections.
- `desk paper status` — inspect the paper portfolio.
- `desk paper pause` / `desk paper resume` — operator controls.
- `desk backtest run ...` — launch a reproducible experiment.
- `desk report ...` — export an experiment/trade report.

CLI output should support human-readable and JSON modes. Machine output needs stable schemas and non-zero exit codes on failures.

## 14. Security and operational safety

### Secrets and credentials

- Initial public-data and paper workflows require no Kraken API key.
- Never store a secret in Git, source code, issue comments, logs, agent prompts, model context, or dashboard responses.
- Use an OS secret store or a narrowly scoped environment-injection mechanism if a future read-only account connection is added.
- Never grant withdrawal permission.
- Never pass secrets through process arguments.
- Redact credentials, account identifiers, and private response bodies from traces.
- The agent orchestrator cannot read the application's secret store.

### Local service security

- Bind the dashboard/API to loopback by default.
- Do not expose an embedded terminal or generic shell.
- Require an explicit, separate deployment design before any network-accessible mode.
- Protect state-changing requests with a local session token and CSRF/origin validation.
- Apply request-size limits, rate limits, and strict input validation.
- Keep user-controlled strings out of shell commands and SQL fragments.

### Fail-closed behavior

If the app loses data connectivity, cannot determine order state, encounters a persistence error, detects a time anomaly, receives invalid agent output, or cannot confirm paper mode, it must stop opening new positions. It must preserve the audit trail and report the cause.

### Operational visibility

Track:

- Market-data age, gaps, reconnects, and symbol coverage.
- CLI version, command latency, exit status, error category, and rate-limit events.
- Agent latency, model/provider, token/cost budgets, timeout, and schema failures.
- Queue depth, task saturation, database health, and disk use.
- Risk rejections, circuit-breaker state, order lifecycle, and reconciliation results.

## 15. Async, concurrency, and performance requirements

All runtime network, process, and database I/O must be asynchronous and non-blocking.

- Use Tokio for async tasks and process supervision.
- Use `tokio::process::Command` for the Kraken CLI; do not use blocking process execution on runtime threads.
- Use async database access and transactions.
- Use bounded channels, bounded task sets, semaphores, timeouts, and cancellation tokens.
- Do not spawn unbounded one-task-per-symbol or one-task-per-agent workloads.
- Coalesce market updates where safe and apply backpressure when consumers lag.
- Keep CPU-heavy backtests, large indicator batches, and statistical analysis off async executor threads using a bounded worker pool or `spawn_blocking` with concurrency limits.
- Make shutdown graceful: stop new work, cancel in-flight research, finish/record safe persistence transactions, and reconcile paper orders on restart.
- Use idempotent handlers and database uniqueness constraints to make retries safe.
- Keep state transitions serialized per portfolio/order aggregate while permitting independent market and research work in parallel.

Performance targets should be set only after profiling a working baseline. Correctness, data freshness, bounded resource use, and safe degradation take precedence over raw scan throughput.

## 16. Proposed repository layout

```text
.
├── README.md
├── PROJECT_PLAN.md
├── AGENTS.md
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── crates/
│   ├── trading-domain/
│   ├── market-data/
│   ├── kraken-adapter/
│   ├── analytics/
│   ├── strategy/
│   ├── risk-engine/
│   ├── execution/
│   ├── backtest/
│   ├── agent-orchestrator/
│   ├── learning/
│   ├── storage/
│   ├── api/
│   ├── cli/
│   └── app/
├── apps/
│   └── dashboard/
├── migrations/
├── config/
│   ├── defaults.toml
│   └── strategies/
├── docs/
│   ├── ARCHITECTURE.md
│   ├── SECURITY.md
│   ├── DATA_CONTRACTS.md
│   ├── STRATEGY_RESEARCH.md
│   ├── TESTING.md
│   └── RUNBOOK.md
├── fixtures/
│   ├── market-data/
│   └── cli-responses/
├── scripts/
└── tests/
    ├── integration/
    ├── contract/
    ├── replay/
    └── safety/
```

This is the target structure, not a mandate to generate every directory at project start. Keep the first workspace small and add boundaries alongside working features.

## 17. Delivery roadmap and exit criteria

### Milestone 0 — Project foundation and contracts

Deliverables:
- Repository conventions, Rust toolchain policy, workspace skeleton, and local developer commands.
- Architecture decision records for data source, persistence, frontend, model providers, and execution modes.
- Threat model and explicit permission matrix.
- Typed domain contracts for symbols, market snapshots, candidates, risk decisions, orders, fills, and audit events.
- Version compatibility policy for Kraken CLI and model adapters.

Exit criteria:
- The project builds from a clean checkout.
- Safety invariants are documented and represented in tests.
- No credentials or live execution paths exist.

### Milestone 1 — Read-only Kraken market data

Status: public REST/WebSocket adapter and CLI scaffold committed on feat/milestone-1-kraken-public-data; Cargo.lock resolution, Rust checks and live REST/WebSocket verification remain outstanding.

Deliverables:
- Public-only async Kraken Spot REST client for AssetPairs, Ticker, OHLC and Depth.
- Public WebSocket v2 instrument catalogue and ticker snapshot/update stream with bounded subscriptions, retaining every symbol update in each message.
- Exact decimal parsing, shared REST pacing, bounded request timeout/response size and typed errors.
- CLI commands for v2 instrument catalogue, REST pair catalogue, ticker, OHLC and depth.
- Documentation and tests proving public market data does not add API-Key/API-Sign headers.

Exit criteria:
- Rust formatting, compilation, tests and Clippy pass.
- Public REST payloads are checked against live Kraken responses.
- Public WebSocket subscription, snapshots, updates, heartbeat handling and reconnect/resubscribe are verified.
- Application-level freshness validation rejects stale data.
- Research, backtesting and paper modes run without an account/API key.
- No private/account/order endpoint exists in kraken-public.

### Milestone 2 — Deterministic analytics and strategy baselines

Status: initial analytics and strategy implementation scaffold committed to feat/milestone-2-deterministic-analytics, stacked on Milestone 1. Rust verification and historical strategy evaluation remain pending.

Deliverables:
- Pure exact-decimal analytics crate with SMA, EMA, Wilder RSI, MACD, Wilder ATR, rolling VWAP, rolling return volatility and Bollinger bands.
- Validated OHLCV candle contract with explicit close-time timestamps and monotonicity/geometry checks.
- Explicit 12-decimal output scale and half-away-from-zero rounding at arithmetic boundaries.
- Versioned trend-following, mean-reversion, breakout and no-trade research baselines.
- Snapshot-linked long-only TradeCandidate proposals with ATR-based stop and configured reward/risk target.
- CLI analyze command consuming public Kraken ticker and completed OHLC candle data.

Exit criteria:
- Rust formatting, compilation, unit tests, Clippy and property tests pass.
- Formula, boundary, timestamp alignment and decimal rounding behavior are verified.
- Each candidate references the exact immutable snapshot, instrument and strategy version.
- Stale snapshots and stale completed-bar series are rejected.
- Strategy performance is evaluated on frozen historical data against no-trade and appropriate benchmarks after modeled costs.
- No agent, strategy rule or UI value can authorize or execute an order.

### Milestone 3 — Historical backtesting and replay

Implementation status: initial scaffold committed on `feat/milestone-3-backtesting-replay` (Draft PR #4); compile, test, lockfile and historical-data evidence gates remain pending.

Deliverables:
- Strict bounded OHLCV CSV ingestion with exact Decimal parsing, continuity and geometry validation.
- Frozen datasets with versioned canonical SHA-256 manifests and integrity rechecks.
- Non-overlapping chronological train/validation/test ranges and expanding-history walk-forward windows.
- Event-driven long-only spot replay; signals occur at completed candle close and entries execute no earlier than the next candle open.
- Explicit fees, adverse half-spread, slippage, directional tick rounding, candle-volume participation limits, partial fills, unfilled orders and pending exits.
- Conservative stop-first resolution when OHLC data cannot disambiguate stop/target order.
- Cost-aware buy-and-hold control, equity/return/drawdown/trade metrics, bounded parameter sensitivity and deterministic experiment IDs.
- Stable report export tied to the frozen dataset hash and exact strategy/execution configuration.

Exit criteria:
- Deterministic replay from verified frozen data and immutable configuration.
- No look-ahead, future leakage, same-close fills or impossible fills in audited test cases.
- Every report records fees, spread, slippage, tick and liquidity assumptions.
- Partial/unfilled order, pending exit and end-of-data open position behavior are tested.
- Strategies failing predefined pass criteria remain research-only.
- Rust workspace formatting, compilation, tests and Clippy pass; Cargo.lock is regenerated.
- Historical dataset provenance and cost-adjusted strategy/no-trade/benchmark comparisons are independently reviewed.

### Milestone 4 — Specialist agent research team

Implementation status: provider-neutral specialist research scaffold committed on `feat/milestone-4-specialist-research-agents` ([Draft PR #5](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/5)); Rust and provider-contract verification remain pending.

Deliverables:
- Typed provider-neutral async interface with Gemini Interactions and loopback-only llama.cpp adapters.
- Snapshot-scoped specialist contracts for market regime, technical, microstructure, supplied news/context, strategy criticism and risk criticism.
- Strict response schema validation and evidence-reference allow-listing.
- Bounded parallel orchestration, per-call/session deadlines, cancellation, token/cost reservations and unknown-cost accounting.
- Provider, requested/reported model, prompt version, snapshot, latency, usage, cost and tool-use provenance.
- Frozen chronological research-set evaluation with future labels isolated from prompts; accuracy, coverage, confidence-gap and confusion-matrix reports.
- Provider and security documentation plus ADR-0005.

Exit criteria:
- Invalid, missing, mismatched, over-budget or timed-out output degrades to incomplete/insufficient evidence, never an approval.
- Tool/function calls are disabled and rejected; agents have no shell, filesystem, exchange, account or order capability.
- Reports are reproducible against frozen input/evidence, dataset hashes and prompt/model versions.
- Unknown provider billing is reported separately; provider costs are reserved before dispatch.
- Rust formatting, compilation, unit/integration tests and Clippy pass; Cargo.lock is regenerated.
- Frozen evaluation labels are independently sourced and temporally valid; performance is evaluated on chronological out-of-sample data.
- Specialist output remains research-only and cannot mutate strategy/risk settings or create executable candidates.

### Milestone 5 — Local paper portfolio and risk engine

Deliverables:
- Local paper account and event-sourced portfolio ledger.
- Position sizing, fees, spread/slippage, limit orders, partial fills, stop/target logic.
- Deterministic pre-trade risk gate and circuit breakers.
- Candidate-to-paper-order lifecycle.
- Dashboard portfolio, risk monitor, manual pause/kill controls, and audit log.

Exit criteria:
- Risk property tests prove no order is created when any mandatory gate fails.
- Concurrent duplicate proposals cannot create duplicate paper orders.
- Restart/recovery reconciles positions and pending orders.
- Every order transition has a durable audit event.

### Milestone 6 — Kraken paper-workspace integration

Deliverables:
- Versioned adapter for the official Kraken paper workspace.
- Explicit workspace creation/verification and safe environment handling.
- Command contract tests against supported CLI releases.
- Reconciliation between local research records and Kraken paper order results.
- Clear operator mode banner and adapter health status.

Exit criteria:
- Paper execution can never silently fall back to live execution.
- Unset/incorrect workspace state blocks all order commands.
- Tests demonstrate the exact allowed command set.
- The AI has no unrestricted access to Kraken MCP tools.

### Milestone 7 — Learning loop and continuous paper validation

Deliverables:
- Forecast lifecycle, calibration, trade post-mortem, and setup statistics.
- Strategy/model/prompt experiment comparison.
- Scheduled scans and monitoring with configurable rate/cost budgets.
- Forward paper-trading reports and benchmark comparison.
- Operational runbook and backup/restore workflow.

Exit criteria:
- Minimum forward-paper evidence gate is met or the system explicitly reports insufficient evidence.
- No strategy is promoted on win rate or gross return alone.
- All performance reports include costs, drawdown, sample size, and benchmark.

### Milestone 8 — Release hardening

Deliverables:
- Dependency and supply-chain review, release checksums/signatures where practical, database backup/restore.
- Local packaging and upgrade/rollback process.
- Security review, UI accessibility review, load/resource profiling, and failure-mode tests.
- Documentation for setup, configuration, operation, and troubleshooting.

Exit criteria:
- Clean-install and upgrade tests pass.
- No unresolved critical/high security findings.
- The application defaults to research/paper and has no enabled live-trading feature.
- Release notes state limitations and evidence, not profit promises.

### Separate future proposal — Live trading

Live trading is not a continuation toggle on the paper executor. It is a separate project proposal requiring:

- A new threat model and security review.
- A distinct live-execution adapter and explicit operator consent.
- Restricted API key permissions, never withdrawal permission.
- Manual order approval by default, per-order limits, kill switch, and reconciliation.
- Small, explicitly configured notional limits and tested failure recovery.
- A documented regulatory, tax, and jurisdiction review appropriate to the operator.
- A new release gate and independent review.

No live-trading implementation should begin merely because paper gates pass.

## 18. Test strategy and quality gates

### Test layers

- **Unit tests:** decimal math, indicators, position sizing, fees, P&L, risk rules, schema validation.
- **Property tests:** risk limits cannot be exceeded; quantity rounding never rounds up; invalid order states are rejected; idempotency holds under concurrency.
- **Contract tests:** Kraken CLI JSON fixtures, version checks, error categories, model-provider schemas, database migrations.
- **Integration tests:** fake Kraken CLI process, fake model providers, database transaction/recovery, API/dashboard contracts.
- **Replay tests:** identical frozen inputs produce identical strategy and simulator outputs.
- **Safety tests:** missing mode, wrong workspace, stale market data, model prompt injection, CLI error, timeout, cancellation, duplicate order, disk full, and database corruption.
- **UI tests:** mode visibility, risk warnings, no-trade explanations, stale-data state, and paper/live labeling.

### Required local checks

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- `cargo test --workspace`
- Frontend lint, typecheck, unit, and production build checks.
- Migration up/down or forward-recovery checks.
- Dependency/license/security audit.
- Reproducible experiment smoke test.

Do not report a check as passing unless it has actually run successfully in the current environment. Keep a local CI script/justfile as the source of truth; do not require paid CI services.

## 19. Configuration and resource budgets

All operational settings must be explicit, validated, and have safe defaults:

- Runtime mode and named paper workspace.
- Watchlist, quote currency, timeframes, and scan cadence.
- Market-data freshness thresholds and rate-limit handling.
- Maximum concurrent symbols, agents, model requests, and backtests.
- Per-analysis, daily, and monthly model cost/token budgets.
- Timeouts, retry limits, output-size limits, and database retention.
- Risk limits and paper starting capital.
- Logging level and sensitive-field redaction.

Configuration changes that affect execution, strategy behavior, risk, or model selection must be versioned and audited.

## 20. Open decisions and default assumptions

Use these defaults unless implementation evidence requires a documented change:

| Decision | Initial default |
|---|---|
| Exchange | Kraken |
| Market | Spot only |
| Runtime | Local-first, single operator |
| Backend | Rust stable, 2024 edition |
| Async runtime | Tokio; bounded non-blocking tasks |
| Dashboard | React + TypeScript + Vite |
| Initial database | SQLite WAL with migrations |
| LLM | Provider abstraction; Claude-compatible first, with Gemini and local-model adapters planned |
| Execution | Local paper simulator first; Kraken paper workspace integration after adapter tests |
| Agent access | Narrow typed application tools; no unrestricted exchange MCP |
| Initial capital | USD 10,000 virtual, configurable |
| Live trading | Not implemented |
| Leverage / derivatives | Out of scope |
| CI | Local deterministic checks first; no paid CI dependency |

## 21. Definition of done for the initial usable release

The project is not considered usable merely because the dashboard renders or agents can discuss a coin. The initial usable release must:

- Install and run locally from documented steps.
- Read and validate Kraken public market data without credentials.
- Display current market state and source freshness.
- Generate structured candidates tied to immutable snapshots.
- Run deterministic strategy and risk calculations.
- Backtest at least one baseline with fees, spread, and slippage.
- Create, monitor, and close local paper trades.
- Persist every proposal, risk decision, order, fill, and exit.
- Recover paper state after restart without duplicate orders.
- Show portfolio, drawdown, exposure, risk status, agent provenance, and audit history.
- Demonstrate that agents cannot access live order/withdrawal capabilities.
- Pass the relevant automated safety and replay tests.
- State clearly when evidence is insufficient to judge a strategy.

**The first deliverable is a safe, inspectable research and paper-trading desk. Profitability is an empirical question to test, never a feature to promise.**

## 22. Upstream references and implementation notes

- [Kraken public REST examples](https://support.kraken.com/articles/360000919986-public-endpoint-examples-you-can-try-them-directly-in-a-web-browser-) — public market data without an API key.
- [Kraken API rate limits](https://support.kraken.com/ca/articles/206548367-what-are-the-api-rate-limits-) — public/private rate-limit guidance.
- [Kraken WebSocket API FAQ](https://support.kraken.com/articles/360022326871-kraken-websocket-api-frequently-asked-questions) — public and private WebSocket endpoints, heartbeats and authentication.
- [Kraken downloadable OHLCVT data](https://support.kraken.com/articles/360047124832-downloadable-historical-ohlcvt-open-high-low-volume-trades-data) — longer historical market data.
- [Official Kraken CLI](https://github.com/krakenfx/kraken-cli) — optional future paper-workspace integration.
- [Crypto Trading Desk](https://github.com/hugoguerrap/crypto-claude-desk) — multi-agent workflow and dashboard design reference.

Upstream interfaces evolve independently. Re-check the API docs, rate limits, release notes and licenses before changing integrations or adding dependencies.


## Milestone 5 implementation status

A local paper portfolio scaffold is now proposed on `feat/milestone-5-paper-portfolio-risk` (Draft PR #6). It includes deterministic risk authorization, an event-sourced local ledger, simulated long Spot fills, a bounded async journal, and CLI journal controls. This remains unverified: Cargo.lock refresh, Rust format/check/test/Clippy, property/concurrency/crash testing and dashboard/API work are outstanding. No private Kraken route or live execution is included.
