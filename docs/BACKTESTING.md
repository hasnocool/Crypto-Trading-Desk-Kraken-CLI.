# Historical backtesting and replay — Milestone 3

## Scope and safety

This crate is a historical research simulator. It does not use authenticated Kraken routes, create exchange orders, or authorize even paper orders. A backtest result is not a forecast, realized return, or evidence that a strategy is profitable.

The engine is synchronous and deterministic. Applications must run large replay jobs on a bounded CPU/blocking worker pool, never directly on an async executor thread. The CLI reads local files asynchronously with a hard size limit, then performs CSV parsing, canonical hashing and replay on Tokio's blocking pool.

## Frozen dataset contract

The CLI accepts one strict CSV schema:

\`\`\`csv
timestamp_ms,open,high,low,close,volume
1735689660000,93000.00,93120.00,92980.00,93080.00,12.345
1735689720000,93080.00,93200.00,93050.00,93150.00,9.876
\`\`\`

- \`timestamp_ms\` is the UTC Unix-millisecond **candle close** timestamp.
- Every price, volume and timestamp is parsed directly into integer/decimal types; there is no binary floating-point conversion.
- The header and six-column order are exact. Quoted fields, implicit timezone parsing, missing values and malformed rows are rejected.
- OHLC geometry, positive prices, nonnegative volume, strictly increasing timestamps and exact interval continuity are checked.
- Missing intervals are rejected rather than silently forward-filled or interpolated.
- The CLI limits an input to 32 MiB. The dataset layer limits it to 2,000,000 bars.

Freezing canonicalizes the parsed decimal values and calculates SHA-256 over a versioned representation containing the dataset identifier, Kraken venue label, instrument, interval, range, row count and every bar. Formatting differences in the input CSV do not change the hash when the parsed values are identical. The manifest also stores schema version, instrument, interval, first/last close timestamps and bar count. \`verify_integrity()\` recomputes the digest before each replay.

## Event and fill model

For each candle, the engine performs the following deterministic sequence:

1. A research candidate produced at the prior completed candle's close may enter only at the next candle's open. A candidate is never filled at the close that generated its signal.
2. The configured adverse half-spread and slippage are applied to the reference price. Buy prices are rounded upward to the configured tick; sell prices are rounded downward.
3. Fees are charged on quote notional on both entry and exit.
4. Per-candle fill capacity is limited to the configured percentage of that candle's base volume. Entry orders are immediate-or-cancel at the next open; a partial entry retains only the filled quantity and records the unfilled remainder.
5. A stop or target is checked against the open first, then the candle's high/low. A stop gap uses the opening price. A target gap uses the opening price. When both stop and target are touched inside one candle and OHLC data cannot reveal which came first, the stop is assumed to happen first.
6. An exit that cannot fully fill remains pending. The remaining amount is modeled as a market exit at later candle opens, subject to the later candle's participation cap.

The engine permits one open long spot position at a time. Position notional is fixed per entry; available cash is checked before filling. A position still open at the end is marked at the final close, not silently liquidated. Marked equity uses that close and does not deduct hypothetical liquidation costs for the still-open amount.

### Assumptions that OHLCV cannot prove

The volume participation cap is a simplified liquidity bound, not an order-book or queue-position simulation. OHLC bars do not disclose exact intrabar event order, exact trade timestamps, spread path, depth, queue priority or the actual volume available at the open. Intrabar stop/target fills are therefore bar-level approximations with a conservative stop-first tie-break. \`FillPhase\` distinguishes open fills from conservative intrabar triggers, while the stored timestamp remains the enclosing candle timestamp.

These outputs must not be described as actual exchange fills. Use trade-level and book-level data, a more detailed market-impact model, and out-of-sample forward paper evidence before making stronger execution claims.

## Chronological evaluation

\`ChronologicalSplit::new\` returns non-overlapping train, validation and test index ranges. `run_backtest_segment` replays a caller-selected segment while using only earlier bars for indicator warm-up. \`walk_forward_windows\` creates expanding-history windows: all bars before a test window are available only to warm up indicators; no candidate is permitted before that window's test start. Each test window gets a fresh simulated cash balance and starts without an inherited position.

\`run_parameter_sensitivity\` evaluates a bounded list of immutable configurations sequentially (maximum 256 per call). Parallel orchestration, persistence and large grid generation belong in a later bounded worker/experiment service, not inside this pure crate.

## Reports and metrics

A report retains the complete `BacktestConfig` used for the run, including position and minimum notionals and every strategy parameter. The stable export writes these parameters alongside the deterministic experiment ID.

A report records:

- Canonical dataset manifest and SHA-256.
- Deterministic experiment ID derived from the dataset hash, selected strategy, evaluation range, strategy parameters, starting cash, fixed position notional, tick size and execution costs.
- Per-fill side, reason, quantity, price, fee, candle timestamp and fill phase.
- Completed-trade average prices, gross P&L, fees and net P&L.
- Unfilled/partial entry outcomes, equity curve, realized P&L, marked total P&L, total return, maximum drawdown, win rate, profit factor and buy-and-hold benchmark P&L.

All monetary and quantity values use \`trading_domain::Decimal\` at explicit 12-decimal arithmetic boundaries. Return, drawdown and win-rate values are expressed in basis points. Profit factor is undefined (\`None\`) when no losing trade exists.

\`render_report_text\` produces a stable line-oriented export with no generation timestamp or nondeterministic map order. Keep the export together with the original CSV, its manifest/hash, exact command line and source revision. The CSV source must remain available; a hash alone cannot reconstruct the dataset.

## CLI

\`\`\`text
desk backtest <csv> <BASE/QUOTE> <interval-ms> <strategy> <tick-size> <fee-bps> <half-spread-bps> <slippage-bps> <participation-bps> [position-notional] [starting-cash] [report-path]
\`\`\`

Strategies are \`trend\`, \`mean-reversion\`, \`breakout\` and \`no-trade\`. Fees, half-spread, slippage and participation are explicit command arguments; they are research assumptions, not inferred Kraken fee tiers or guaranteed market conditions. \`position-notional\` defaults to 100 quote units and starting cash defaults to 10,000 quote units. The minimum notional is currently fixed at 5 quote units. Supply the correct instrument tick size; the CLI intentionally does not guess it.

## Validation still required

The crate includes deterministic fixtures for canonical hashes, CSV validation, split boundaries, next-open entry, conservative stop-first execution, unfilled-order reasons and walk-forward windows. These tests are source code only until the Rust toolchain runs them.

Before Milestone 3 is complete:

- Run formatting, workspace check, unit/integration tests and Clippy on a Rust-enabled host.
- Refresh \`Cargo.lock\` through Cargo.
- Add property tests for fill quantity caps, fee arithmetic, tick rounding, cash conservation and P&L reconciliation.
- Add frozen historical datasets with independently checked source provenance and hashes.
- Audit no-look-ahead behavior over all strategies, gap scenarios, partial entry/exit, end-of-data open positions and chronological windows.
- Compare strategy, no-trade and buy-and-hold controls after all modeled costs, and publish sample size, drawdown and uncertainty.

Synthetic fixtures validate code paths; they are not historical exchange validation and do not demonstrate profitability.
