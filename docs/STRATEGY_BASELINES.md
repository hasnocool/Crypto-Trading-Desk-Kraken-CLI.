# Strategy baseline contract — Milestone 2

## Purpose

The first strategy layer provides four deterministic controls against the same frozen inputs: trend-following, mean-reversion, breakout, and no-trade. Strategies emit research candidates only. They do not approve or execute orders.

## Input contract

- Chronologically ordered completed OHLCV bars.
- Each bar timestamp is its UTC Unix-millisecond close time.
- A validated MarketSnapshot with immutable snapshot ID and canonical instrument.
- An explicit evaluation now_ms supplied by live orchestration or historical replay.
- A versioned StrategyConfig with indicator windows, ATR stop multiplier, reward/risk multiple, candidate TTL, freshness threshold and candle interval.

Do not feed the in-progress final Kraken OHLC candle into completed-bar indicators.

## Rules — version 1.0.0

| Strategy | Entry condition | Initial stop | Initial target |
|---|---|---|---|
| Trend following | EMA(12) > EMA(26), close > EMA(12), RSI(14) between 50 and 70 | Entry − 2 × ATR(14) | Entry + 2 × stop distance |
| Mean reversion | Close < lower Bollinger(20, 2σ), RSI(14) ≤ 30 | Entry − 2 × ATR(14) | Entry + 2 × stop distance |
| Breakout | Close > preceding 20-bar high and volume > 1.5 × preceding average volume | Entry − 2 × ATR(14) | Entry + 2 × stop distance |
| No-trade | Always | None | None |

These are simple research baselines, not optimized parameters or personalized trading recommendations. Spot candidates are long-only in this milestone.

## Indicator contract

- SMA is the arithmetic mean over the trailing period.
- EMA is seeded by the first-period SMA, then updated using alpha = 2 / (period + 1).
- RSI and ATR use Wilder smoothing.
- MACD is the difference between fast and slow EMA plus a signal EMA and histogram.
- VWAP uses typical price (high + low + close) / 3 multiplied by volume over a rolling window. A window with zero total volume yields no VWAP point instead of an error; zero-volume bars are valid input.
- Rolling volatility is population standard deviation of simple close-to-close returns; it is not annualized.
- Bollinger bands use the population standard deviation of closing prices.

Indicator arithmetic uses trading-domain Decimal, a 12-decimal output scale and half-away-from-zero rounding at explicitly defined multiplication/division boundaries. No financial value is converted through f32/f64.

## Output contract

Each evaluation contains strategy ID/version, source snapshot ID, signal enum, computed features, explanation reasons and optional TradeCandidate. A candidate preserves the exact input snapshot ID and instrument, evaluation timestamp, expiry, entry, stop, target and thesis.

The candidate is not an exchange order. Only the deterministic risk engine in a later milestone may authorize a paper-order intent. There is no live execution capability.

## Freshness and determinism

The evaluator receives now_ms explicitly and never reads the system clock. The snapshot must be Valid and within max_snapshot_age_ms. The most recent completed bar must be no older than the configured number of candle intervals (bar_interval_ms × max_bar_age_intervals). Invalid OHLC geometry, non-monotonic timestamps, missing price, stale snapshots, stale bars, invalid configuration and arithmetic overflow fail closed.

Historical replay supplies historical timestamps and frozen inputs to reproduce the same evaluation. Candidate IDs are derived from strategy ID, strategy version and snapshot ID.

## Validation still required

Unit fixtures exercise formulas and boundary cases, but they do not establish strategy profitability or retail/live market behavior. Before any baseline is promoted, compare it with the no-trade baseline and suitable market benchmarks on frozen chronological datasets, include fee/spread/slippage assumptions, and report drawdown, sample size and uncertainty.
