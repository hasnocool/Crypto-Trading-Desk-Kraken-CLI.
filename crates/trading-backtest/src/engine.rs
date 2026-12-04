use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fmt::Write as _;
use std::ops::Range;
use trading_analytics::{IndicatorError, OhlcvBar};
use trading_domain::{DataQuality, Decimal, MarketSnapshot};
use trading_strategy::{BaselineStrategy, StrategyConfig, StrategyError, evaluate_baseline};

use crate::dataset::{DatasetError, FrozenDataset, WalkForwardWindow, walk_forward_windows};

const OUTPUT_SCALE: u32 = 12;
const BASIS_POINTS: i128 = 10_000;
const STRATEGY_VERSION_FALLBACK: &str = "1.0.0";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExecutionModel {
    /// Commission charged on each side, in basis points of quote notional.
    pub fee_bps: u16,
    /// Half-spread applied adversely to each simulated market fill.
    pub half_spread_bps: u16,
    /// Additional adverse slippage applied to each simulated market fill.
    pub slippage_bps: u16,
    /// Maximum fraction of each candle's reported base volume available to this
    /// simulation, in basis points. This is a capacity bound, not a queue model.
    pub max_participation_bps: u16,
    /// Instrument-specific price increment. Buys round up; sells round down.
    pub tick_size: Decimal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BacktestConfig {
    pub strategy: BaselineStrategy,
    pub strategy_config: StrategyConfig,
    pub starting_cash: Decimal,
    pub position_notional: Decimal,
    pub minimum_notional: Decimal,
    pub execution: ExecutionModel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BacktestError {
    InvalidConfiguration,
    InvalidDataset,
    ArithmeticOverflow,
    TooManySensitivityRuns,
    Dataset(DatasetError),
    Strategy(StrategyError),
}

impl From<DatasetError> for BacktestError {
    fn from(value: DatasetError) -> Self {
        Self::Dataset(value)
    }
}
impl From<StrategyError> for BacktestError {
    fn from(value: StrategyError) -> Self {
        Self::Strategy(value)
    }
}

impl std::fmt::Display for BacktestError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for BacktestError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FillSide {
    Buy,
    Sell,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FillPhase {
    AtOpen,
    IntrabarConservative,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FillReason {
    Entry,
    StopLoss,
    TakeProfit,
    PendingExit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExitReason {
    StopLoss,
    TakeProfit,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnfilledReason {
    Expired,
    NoLiquidity,
    GapInvalidated,
    BelowMinimumNotional,
    InsufficientCash,
    PartialFill,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SimulatedFill {
    /// OHLCV candle timestamp; intrabar fills are not assigned fabricated ticks.
    pub bar_timestamp_ms: i64,
    pub phase: FillPhase,
    pub side: FillSide,
    pub reason: FillReason,
    pub quantity: Decimal,
    pub price: Decimal,
    pub fee_paid: Decimal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrderOutcome {
    pub candidate_id: String,
    pub bar_timestamp_ms: i64,
    pub requested_quantity: Decimal,
    pub filled_quantity: Decimal,
    pub unfilled_reason: Option<UnfilledReason>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompletedTrade {
    pub candidate_id: String,
    pub entry_bar_timestamp_ms: i64,
    pub exit_bar_timestamp_ms: i64,
    pub quantity: Decimal,
    pub average_entry_price: Decimal,
    pub average_exit_price: Decimal,
    pub gross_pnl: Decimal,
    pub fees_paid: Decimal,
    pub net_pnl: Decimal,
    pub exit_reason: ExitReason,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenPositionSummary {
    pub candidate_id: String,
    pub remaining_quantity: Decimal,
    pub average_entry_price: Decimal,
    pub stop: Decimal,
    pub target: Decimal,
    pub pending_exit: Option<ExitReason>,
    pub gross_unrealized_pnl_at_close: Decimal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EquityPoint {
    pub bar_timestamp_ms: i64,
    /// Cash plus remaining base quantity valued at the candle close (mid/last).
    /// Estimated liquidation costs are not deducted from this mark.
    pub equity: Decimal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BacktestMetrics {
    pub starting_cash: Decimal,
    pub final_cash: Decimal,
    pub final_equity: Decimal,
    pub total_net_pnl: Decimal,
    pub realized_net_pnl: Decimal,
    pub buy_and_hold_net_pnl: Decimal,
    pub total_return_bps: Decimal,
    pub max_drawdown_bps: Decimal,
    pub win_rate_bps: Decimal,
    /// None means there were no losing trades, so the ratio is undefined.
    pub profit_factor: Option<Decimal>,
    pub fees_paid: Decimal,
    pub completed_trades: usize,
    pub winning_trades: usize,
    pub losing_trades: usize,
    pub unfilled_orders: usize,
    pub partial_entry_fills: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BacktestReport {
    pub experiment_id: String,
    pub dataset: crate::DatasetManifest,
    pub strategy_id: String,
    pub strategy_version: String,
    pub evaluation_start_ms: i64,
    pub evaluation_end_ms: i64,
    pub execution: ExecutionModel,
    /// Complete immutable configuration used to produce this report.
    pub config: BacktestConfig,
    pub metrics: BacktestMetrics,
    pub completed_trades: Vec<CompletedTrade>,
    pub fills: Vec<SimulatedFill>,
    pub order_outcomes: Vec<OrderOutcome>,
    pub equity_curve: Vec<EquityPoint>,
    pub open_position: Option<OpenPositionSummary>,
}

#[derive(Clone, Debug)]
struct Position {
    candidate_id: String,
    entry_bar_timestamp_ms: i64,
    entry_quantity: Decimal,
    remaining_quantity: Decimal,
    entry_notional: Decimal,
    entry_fee: Decimal,
    exit_quantity: Decimal,
    exit_notional: Decimal,
    exit_fee: Decimal,
    stop: Decimal,
    target: Decimal,
    exit_reason: Option<ExitReason>,
}

impl Position {
    fn average_entry_price(&self) -> Result<Decimal, BacktestError> {
        div(self.entry_notional, self.entry_quantity)
    }

    fn complete(self, exit_bar_timestamp_ms: i64) -> Result<CompletedTrade, BacktestError> {
        if self.remaining_quantity.is_positive()
            || self.exit_quantity != self.entry_quantity
            || !self.exit_quantity.is_positive()
        {
            return Err(BacktestError::InvalidDataset);
        }
        let average_entry_price = div(self.entry_notional, self.entry_quantity)?;
        let average_exit_price = div(self.exit_notional, self.exit_quantity)?;
        let gross_pnl = sub(self.exit_notional, self.entry_notional)?;
        let fees_paid = add(self.entry_fee, self.exit_fee)?;
        let net_pnl = sub(gross_pnl, fees_paid)?;
        Ok(CompletedTrade {
            candidate_id: self.candidate_id,
            entry_bar_timestamp_ms: self.entry_bar_timestamp_ms,
            exit_bar_timestamp_ms,
            quantity: self.entry_quantity,
            average_entry_price,
            average_exit_price,
            gross_pnl,
            fees_paid,
            net_pnl,
            exit_reason: self.exit_reason.ok_or(BacktestError::InvalidDataset)?,
        })
    }
}

impl BacktestConfig {
    pub fn validate(&self, interval_ms: i64) -> Result<(), BacktestError> {
        let execution_cost = u32::from(self.execution.half_spread_bps)
            .checked_add(u32::from(self.execution.slippage_bps))
            .ok_or(BacktestError::InvalidConfiguration)?;
        if !self.starting_cash.is_positive()
            || !self.position_notional.is_positive()
            || !self.minimum_notional.is_positive()
            || !self.execution.tick_size.is_positive()
            || self.execution.fee_bps > 10_000
            || execution_cost >= 10_000
            || self.execution.max_participation_bps == 0
            || self.execution.max_participation_bps > 10_000
            || self
                .position_notional
                .checked_cmp(self.starting_cash)
                .is_none_or(|v| v.is_gt())
            || self.strategy_config.bar_interval_ms != interval_ms
            || self.strategy_config.max_snapshot_age_ms <= 0
            || self.strategy_config.candidate_ttl_ms <= 0
        {
            return Err(BacktestError::InvalidConfiguration);
        }
        Ok(())
    }
}

pub fn run_backtest(
    dataset: &FrozenDataset,
    config: BacktestConfig,
) -> Result<BacktestReport, BacktestError> {
    run_backtest_segment(dataset, config, 0..dataset.bars().len())
}

/// Run a non-overlapping chronological segment. Earlier bars are available
/// only as indicator warm-up and cannot create orders or affect cash.
pub fn run_backtest_segment(
    dataset: &FrozenDataset,
    config: BacktestConfig,
    evaluation_range: Range<usize>,
) -> Result<BacktestReport, BacktestError> {
    run_backtest_range(
        dataset,
        config,
        evaluation_range.start,
        evaluation_range.end,
    )
}

/// Run only a walk-forward test segment. Bars before test_start are available
/// to indicators as chronological warm-up but cannot create orders or affect cash.
pub fn run_backtest_window(
    dataset: &FrozenDataset,
    config: BacktestConfig,
    window: &WalkForwardWindow,
) -> Result<BacktestReport, BacktestError> {
    run_backtest_segment(dataset, config, window.test_start()..window.test_end())
}

pub fn run_walk_forward(
    dataset: &FrozenDataset,
    config: BacktestConfig,
    warmup_bars: usize,
    test_bars: usize,
    step_bars: usize,
) -> Result<Vec<BacktestReport>, BacktestError> {
    let windows = walk_forward_windows(dataset.bars().len(), warmup_bars, test_bars, step_bars)?;
    windows
        .iter()
        .map(|window| run_backtest_window(dataset, config, window))
        .collect()
}

/// Evaluate each immutable configuration independently. The caller must bound
/// CPU concurrency; this function intentionally performs deterministic sync work.
pub fn run_parameter_sensitivity(
    dataset: &FrozenDataset,
    configs: &[BacktestConfig],
) -> Result<Vec<BacktestReport>, BacktestError> {
    if configs.is_empty() || configs.len() > 256 {
        return Err(BacktestError::TooManySensitivityRuns);
    }
    configs
        .iter()
        .copied()
        .map(|config| run_backtest(dataset, config))
        .collect()
}

fn run_backtest_range(
    dataset: &FrozenDataset,
    config: BacktestConfig,
    evaluation_start_index: usize,
    evaluation_end_index: usize,
) -> Result<BacktestReport, BacktestError> {
    dataset.verify_integrity()?;
    let bars = dataset.bars();
    if evaluation_start_index >= evaluation_end_index
        || evaluation_end_index > bars.len()
        || evaluation_end_index - evaluation_start_index < 1
    {
        return Err(BacktestError::InvalidDataset);
    }
    config.validate(dataset.manifest().bar_interval_ms())?;

    let start_bar = &bars[evaluation_start_index];
    let end_bar = &bars[evaluation_end_index - 1];
    let interval_ms = dataset.manifest().bar_interval_ms();
    let start_open_ms = start_bar
        .timestamp_ms
        .checked_sub(interval_ms)
        .ok_or(BacktestError::InvalidDataset)?;

    let mut cash = config.starting_cash;
    let mut total_fees = Decimal::zero();
    let mut pending_entry = None;
    let mut position: Option<Position> = None;
    let mut completed_trades = Vec::new();
    let mut fills = Vec::new();
    let mut order_outcomes = Vec::new();
    let mut equity_curve = Vec::with_capacity(evaluation_end_index - evaluation_start_index + 1);
    let mut unfilled_orders = 0_usize;
    let mut partial_entry_fills = 0_usize;
    let mut realized_net_pnl = Decimal::zero();
    let mut peak_equity = config.starting_cash;
    let mut max_drawdown_bps = Decimal::zero();
    let mut strategy_version = STRATEGY_VERSION_FALLBACK.to_owned();

    equity_curve.push(EquityPoint {
        bar_timestamp_ms: start_open_ms,
        equity: config.starting_cash,
    });

    for (index, bar) in bars[..evaluation_end_index].iter().enumerate() {
        let open_time_ms = bar
            .timestamp_ms
            .checked_sub(interval_ms)
            .ok_or(BacktestError::InvalidDataset)?;
        let mut remaining_capacity =
            capacity_for_bar(bar.volume, config.execution.max_participation_bps)?;

        // A candidate created at the prior close can only fill at this bar's open.
        if index >= evaluation_start_index {
            if let Some(candidate) = pending_entry.take() {
                let outcome = try_entry(
                    &candidate,
                    bar,
                    open_time_ms,
                    &mut remaining_capacity,
                    &mut cash,
                    config,
                )?;
                if outcome.position.is_none() {
                    unfilled_orders += 1;
                }
                if outcome.partial {
                    partial_entry_fills += 1;
                }
                order_outcomes.push(outcome.order_outcome);
                if let Some(new_position) = outcome.position {
                    let fee = outcome.entry_fee;
                    total_fees = add(total_fees, fee)?;
                    fills.push(outcome.fill.ok_or(BacktestError::InvalidDataset)?);
                    position = Some(new_position);
                }
            }
        } else {
            pending_entry = None;
        }

        // Stops/targets are checked after an open fill. If both price levels
        // trade inside one OHLC candle, stop loss wins (conservative ordering).
        let mut closed_trade = None;
        if let Some(active) = position.as_mut() {
            let trigger = if let Some(reason) = active.exit_reason {
                Some((reason, bar.open, FillPhase::AtOpen, FillReason::PendingExit))
            } else {
                exit_trigger(active, bar)?
            };
            if let Some((reason, reference_price, phase, fill_reason)) = trigger {
                active.exit_reason = Some(reason);
                let result = execute_exit(
                    active,
                    ExitRequest {
                        timestamp_ms: bar.timestamp_ms,
                        reference_price,
                        phase,
                        reason: fill_reason,
                        remaining_capacity: &mut remaining_capacity,
                        cash: &mut cash,
                        total_fees: &mut total_fees,
                        fills: &mut fills,
                        execution: config.execution,
                    },
                )?;
                if let Some(trade) = result {
                    closed_trade = Some(trade);
                }
            }
        }
        if let Some(trade) = closed_trade {
            realized_net_pnl = add(realized_net_pnl, trade.net_pnl)?;
            completed_trades.push(trade);
            position = None;
        }

        let marked_position = match position.as_ref() {
            Some(active) => mul(active.remaining_quantity, bar.close)?,
            None => Decimal::zero(),
        };
        let equity = add(cash, marked_position)?;
        if equity
            .checked_cmp(peak_equity)
            .ok_or(BacktestError::ArithmeticOverflow)?
            .is_gt()
        {
            peak_equity = equity;
        }
        let drawdown = if peak_equity.is_positive() {
            div(sub(peak_equity, equity)?, peak_equity)?
                .checked_mul_to_scale(decimal(10_000)?, OUTPUT_SCALE)
                .ok_or(BacktestError::ArithmeticOverflow)?
        } else {
            Decimal::zero()
        };
        if drawdown
            .checked_cmp(max_drawdown_bps)
            .ok_or(BacktestError::ArithmeticOverflow)?
            .is_gt()
        {
            max_drawdown_bps = drawdown;
        }
        if index >= evaluation_start_index {
            equity_curve.push(EquityPoint {
                bar_timestamp_ms: bar.timestamp_ms,
                equity,
            });
        }

        // Strategy evaluation happens only after the completed bar is known.
        // The evaluator receives exactly bars[0..=index], never future candles.
        if index >= evaluation_start_index && position.is_none() && pending_entry.is_none() {
            let snapshot_id = format!("{}:{}", dataset.manifest().dataset_id(), bar.timestamp_ms,);
            let snapshot = MarketSnapshot {
                snapshot_id,
                instrument: dataset.manifest().instrument().clone(),
                observed_at_ms: bar.timestamp_ms,
                received_at_ms: bar.timestamp_ms,
                bid: None,
                ask: None,
                last: Some(bar.close),
                base_volume_24h: None,
                quality: DataQuality::Valid,
            };
            match evaluate_baseline(
                config.strategy,
                &bars[..=index],
                &snapshot,
                bar.timestamp_ms,
                config.strategy_config,
            ) {
                Ok(evaluation) => {
                    strategy_version = evaluation.strategy_version;
                    pending_entry = evaluation.candidate;
                }
                Err(StrategyError::Indicator(IndicatorError::InsufficientData)) => {}
                // Any other strategy failure aborts the replay. This is a
                // deliberate fail-closed choice: a bar the strategy cannot
                // evaluate (for example a degenerate candle that makes the
                // derived stop non-positive) means the run's results cannot
                // be trusted, so no partial report is emitted.
                Err(error) => return Err(BacktestError::Strategy(error)),
            }
        }
    }

    let last_close = end_bar.close;
    // A candidate created on the final evaluation bar can never be attempted
    // (no next bar exists). Record it as an expired order so the report
    // reflects candidate volume honestly instead of dropping it silently.
    if let Some(candidate) = pending_entry.take() {
        let requested_quantity = div(
            config.position_notional,
            adjusted_price(last_close, true, config.execution)?,
        )?;
        order_outcomes.push(OrderOutcome {
            candidate_id: candidate.candidate_id.as_str().to_owned(),
            bar_timestamp_ms: end_bar.timestamp_ms,
            requested_quantity,
            filled_quantity: Decimal::zero(),
            unfilled_reason: Some(UnfilledReason::Expired),
        });
        unfilled_orders += 1;
    }
    let open_position = position.as_ref().map(|active| {
        let average_entry_price = active.average_entry_price();
        let unrealized = average_entry_price
            .and_then(|entry| sub(last_close, entry))
            .and_then(|difference| mul(difference, active.remaining_quantity));
        (average_entry_price, unrealized)
    });
    let open_position = match (position.as_ref(), open_position) {
        (Some(active), Some((Ok(entry), Ok(unrealized)))) => Some(OpenPositionSummary {
            candidate_id: active.candidate_id.clone(),
            remaining_quantity: active.remaining_quantity,
            average_entry_price: entry,
            stop: active.stop,
            target: active.target,
            pending_exit: active.exit_reason,
            gross_unrealized_pnl_at_close: unrealized,
        }),
        (Some(_), _) => return Err(BacktestError::ArithmeticOverflow),
        (None, _) => None,
    };

    let final_cash = cash;
    let final_equity = add(
        final_cash,
        open_position
            .as_ref()
            .map_or(Ok(Decimal::zero()), |active| {
                mul(active.remaining_quantity, last_close)
            })?,
    )?;
    let total_net_pnl = sub(final_equity, config.starting_cash)?;
    let total_return_bps = div(total_net_pnl, config.starting_cash)?
        .checked_mul_to_scale(decimal(10_000)?, OUTPUT_SCALE)
        .ok_or(BacktestError::ArithmeticOverflow)?;
    let (winning_trades, losing_trades, gross_wins, gross_losses) =
        trade_totals(&completed_trades)?;
    let trade_count = completed_trades.len();
    let win_rate_bps = if trade_count == 0 {
        Decimal::zero()
    } else {
        div(
            decimal(
                i128::try_from(winning_trades).map_err(|_| BacktestError::ArithmeticOverflow)?,
            )?,
            decimal(i128::try_from(trade_count).map_err(|_| BacktestError::ArithmeticOverflow)?)?,
        )?
        .checked_mul_to_scale(decimal(10_000)?, OUTPUT_SCALE)
        .ok_or(BacktestError::ArithmeticOverflow)?
    };
    let profit_factor = if gross_losses.is_positive() {
        Some(div(gross_wins, gross_losses)?)
    } else {
        None
    };
    let buy_and_hold_net_pnl =
        buy_and_hold_benchmark(&bars[evaluation_start_index..evaluation_end_index], config)?;
    let experiment_id = build_experiment_id(
        dataset.manifest().sha256(),
        config,
        start_bar.timestamp_ms,
        end_bar.timestamp_ms,
    );

    Ok(BacktestReport {
        experiment_id,
        dataset: dataset.manifest().clone(),
        strategy_id: config.strategy.id().to_owned(),
        strategy_version,
        evaluation_start_ms: start_bar.timestamp_ms,
        evaluation_end_ms: end_bar.timestamp_ms,
        execution: config.execution,
        config,
        metrics: BacktestMetrics {
            starting_cash: config.starting_cash,
            final_cash,
            final_equity,
            total_net_pnl,
            realized_net_pnl,
            buy_and_hold_net_pnl,
            total_return_bps,
            max_drawdown_bps,
            win_rate_bps,
            profit_factor,
            fees_paid: total_fees,
            completed_trades: trade_count,
            winning_trades,
            losing_trades,
            unfilled_orders,
            partial_entry_fills,
        },
        completed_trades,
        fills,
        order_outcomes,
        equity_curve,
        open_position,
    })
}

struct EntryOutcome {
    position: Option<Position>,
    fill: Option<SimulatedFill>,
    entry_fee: Decimal,
    partial: bool,
    order_outcome: OrderOutcome,
}

fn try_entry(
    candidate: &trading_domain::TradeCandidate,
    bar: &OhlcvBar,
    open_time_ms: i64,
    remaining_capacity: &mut Decimal,
    cash: &mut Decimal,
    config: BacktestConfig,
) -> Result<EntryOutcome, BacktestError> {
    let fill_price = adjusted_price(bar.open, true, config.execution)?;
    let requested_quantity = div(config.position_notional, fill_price)?;
    let mut order = OrderOutcome {
        candidate_id: candidate.candidate_id.as_str().to_owned(),
        bar_timestamp_ms: bar.timestamp_ms,
        requested_quantity,
        filled_quantity: Decimal::zero(),
        unfilled_reason: None,
    };
    let empty = |reason| EntryOutcome {
        position: None,
        fill: None,
        entry_fee: Decimal::zero(),
        partial: false,
        order_outcome: OrderOutcome {
            candidate_id: order.candidate_id.clone(),
            bar_timestamp_ms: order.bar_timestamp_ms,
            requested_quantity,
            filled_quantity: Decimal::zero(),
            unfilled_reason: Some(reason),
        },
    };

    if open_time_ms < candidate.created_at_ms || open_time_ms > candidate.expires_at_ms {
        return Ok(empty(UnfilledReason::Expired));
    }

    if cmp(fill_price, candidate.stop)?.is_le() || cmp(fill_price, candidate.target)?.is_ge() {
        return Ok(empty(UnfilledReason::GapInvalidated));
    }
    if !remaining_capacity.is_positive() {
        return Ok(empty(UnfilledReason::NoLiquidity));
    }

    let fee_per_unit = fee_for_notional(fill_price, config.execution.fee_bps)?;
    let unit_cost = add(fill_price, fee_per_unit)?;
    let affordable = div(*cash, unit_cost)?;
    let fill_quantity = min_decimal(
        requested_quantity,
        min_decimal(*remaining_capacity, affordable)?,
    )?;
    if !fill_quantity.is_positive() {
        return Ok(empty(UnfilledReason::InsufficientCash));
    }
    let notional = mul(fill_price, fill_quantity)?;
    if cmp(notional, config.minimum_notional)?.is_lt() {
        return Ok(empty(UnfilledReason::BelowMinimumNotional));
    }
    let fee_paid = fee_for_notional(notional, config.execution.fee_bps)?;
    let total_cost = add(notional, fee_paid)?;
    if cmp(total_cost, *cash)?.is_gt() {
        return Ok(empty(UnfilledReason::InsufficientCash));
    }
    *cash = sub(*cash, total_cost)?;
    *remaining_capacity = sub(*remaining_capacity, fill_quantity)?;

    order.filled_quantity = fill_quantity;
    let partial = cmp(fill_quantity, requested_quantity)?.is_lt();
    if partial {
        order.unfilled_reason = Some(UnfilledReason::PartialFill);
    }

    let position = Position {
        candidate_id: candidate.candidate_id.as_str().to_owned(),
        entry_bar_timestamp_ms: bar.timestamp_ms,
        entry_quantity: fill_quantity,
        remaining_quantity: fill_quantity,
        entry_notional: notional,
        entry_fee: fee_paid,
        exit_quantity: Decimal::zero(),
        exit_notional: Decimal::zero(),
        exit_fee: Decimal::zero(),
        stop: candidate.stop,
        target: candidate.target,
        exit_reason: None,
    };
    let fill = SimulatedFill {
        bar_timestamp_ms: bar.timestamp_ms,
        phase: FillPhase::AtOpen,
        side: FillSide::Buy,
        reason: FillReason::Entry,
        quantity: fill_quantity,
        price: fill_price,
        fee_paid,
    };
    Ok(EntryOutcome {
        position: Some(position),
        fill: Some(fill),
        entry_fee: fee_paid,
        partial,
        order_outcome: order,
    })
}

fn exit_trigger(
    position: &Position,
    bar: &OhlcvBar,
) -> Result<Option<(ExitReason, Decimal, FillPhase, FillReason)>, BacktestError> {
    let stop_open = cmp(bar.open, position.stop)?;
    let target_open = cmp(bar.open, position.target)?;
    if stop_open.is_le() {
        return Ok(Some((
            ExitReason::StopLoss,
            bar.open,
            FillPhase::AtOpen,
            FillReason::StopLoss,
        )));
    }
    if target_open.is_ge() {
        return Ok(Some((
            ExitReason::TakeProfit,
            bar.open,
            FillPhase::AtOpen,
            FillReason::TakeProfit,
        )));
    }
    if cmp(bar.low, position.stop)?.is_le() {
        return Ok(Some((
            ExitReason::StopLoss,
            position.stop,
            FillPhase::IntrabarConservative,
            FillReason::StopLoss,
        )));
    }
    if cmp(bar.high, position.target)?.is_ge() {
        return Ok(Some((
            ExitReason::TakeProfit,
            position.target,
            FillPhase::IntrabarConservative,
            FillReason::TakeProfit,
        )));
    }
    Ok(None)
}

/// Bundled exit-execution inputs for [`execute_exit`].
struct ExitRequest<'a> {
    timestamp_ms: i64,
    reference_price: Decimal,
    phase: FillPhase,
    reason: FillReason,
    remaining_capacity: &'a mut Decimal,
    cash: &'a mut Decimal,
    total_fees: &'a mut Decimal,
    fills: &'a mut Vec<SimulatedFill>,
    execution: ExecutionModel,
}

fn execute_exit(
    position: &mut Position,
    request: ExitRequest<'_>,
) -> Result<Option<CompletedTrade>, BacktestError> {
    let ExitRequest {
        timestamp_ms,
        reference_price,
        phase,
        reason,
        remaining_capacity,
        cash,
        total_fees,
        fills,
        execution,
    } = request;
    let quantity = min_decimal(position.remaining_quantity, *remaining_capacity)?;
    if !quantity.is_positive() {
        return Ok(None);
    }
    let price = adjusted_price(reference_price, false, execution)?;
    let notional = mul(price, quantity)?;
    let fee_paid = fee_for_notional(notional, execution.fee_bps)?;
    let proceeds = sub(notional, fee_paid)?;
    *cash = add(*cash, proceeds)?;
    *total_fees = add(*total_fees, fee_paid)?;
    *remaining_capacity = sub(*remaining_capacity, quantity)?;
    position.remaining_quantity = sub(position.remaining_quantity, quantity)?;
    position.exit_quantity = add(position.exit_quantity, quantity)?;
    position.exit_notional = add(position.exit_notional, notional)?;
    position.exit_fee = add(position.exit_fee, fee_paid)?;

    // The timestamp remains the enclosing candle timestamp. OHLC data cannot
    // reveal an exact intrabar execution time.
    let fill = SimulatedFill {
        bar_timestamp_ms: timestamp_ms,
        phase,
        side: FillSide::Sell,
        reason,
        quantity,
        price,
        fee_paid,
    };
    fills.push(fill);
    if !position.remaining_quantity.is_positive() {
        let completed = position.clone().complete(timestamp_ms)?;
        Ok(Some(completed))
    } else {
        Ok(None)
    }
}

fn capacity_for_bar(volume: Decimal, participation_bps: u16) -> Result<Decimal, BacktestError> {
    mul(volume, decimal(i128::from(participation_bps))?)
        .and_then(|value| div(value, decimal(BASIS_POINTS)?))
}

fn adjusted_price(
    reference: Decimal,
    is_buy: bool,
    execution: ExecutionModel,
) -> Result<Decimal, BacktestError> {
    let adverse_bps = u32::from(execution.half_spread_bps)
        .checked_add(u32::from(execution.slippage_bps))
        .ok_or(BacktestError::InvalidConfiguration)?;
    let factor = if is_buy {
        BASIS_POINTS.checked_add(i128::from(adverse_bps))
    } else {
        BASIS_POINTS.checked_sub(i128::from(adverse_bps))
    }
    .ok_or(BacktestError::InvalidConfiguration)?;
    let unrounded = div(mul(reference, decimal(factor)?)?, decimal(BASIS_POINTS)?)?;
    round_to_tick(unrounded, execution.tick_size, is_buy)
}

fn round_to_tick(
    price: Decimal,
    tick_size: Decimal,
    round_up: bool,
) -> Result<Decimal, BacktestError> {
    if !price.is_positive() || !tick_size.is_positive() {
        return Err(BacktestError::InvalidConfiguration);
    }
    let scale = price.scale().max(tick_size.scale());
    let price_factor = pow10(scale - price.scale())?;
    let tick_factor = pow10(scale - tick_size.scale())?;
    let price_units = price
        .coefficient()
        .checked_mul(price_factor)
        .ok_or(BacktestError::ArithmeticOverflow)?;
    let tick_units = tick_size
        .coefficient()
        .checked_mul(tick_factor)
        .ok_or(BacktestError::ArithmeticOverflow)?;
    if price_units <= 0 || tick_units <= 0 {
        return Err(BacktestError::InvalidConfiguration);
    }
    let quotient = price_units / tick_units;
    let remainder = price_units % tick_units;
    let units = if round_up && remainder != 0 {
        quotient
            .checked_add(1)
            .ok_or(BacktestError::ArithmeticOverflow)?
    } else {
        quotient
    };
    let multiplier = Decimal::new(units, 0).map_err(|_| BacktestError::ArithmeticOverflow)?;
    let rounded = tick_size
        .checked_mul_to_scale(multiplier, tick_size.scale())
        .ok_or(BacktestError::ArithmeticOverflow)?;
    if rounded.is_positive() {
        Ok(rounded)
    } else {
        Err(BacktestError::InvalidConfiguration)
    }
}

fn fee_for_notional(notional: Decimal, fee_bps: u16) -> Result<Decimal, BacktestError> {
    div(
        mul(notional, decimal(i128::from(fee_bps))?)?,
        decimal(BASIS_POINTS)?,
    )
}

fn buy_and_hold_benchmark(
    bars: &[OhlcvBar],
    config: BacktestConfig,
) -> Result<Decimal, BacktestError> {
    let first = bars.first().ok_or(BacktestError::InvalidDataset)?;
    let last = bars.last().ok_or(BacktestError::InvalidDataset)?;
    let entry_price = adjusted_price(first.open, true, config.execution)?;
    // Size by the adjusted entry price so the benchmark pays the same spread
    // and slippage costs as the strategy path.
    let desired = div(config.position_notional, entry_price)?;
    let capacity = capacity_for_bar(first.volume, config.execution.max_participation_bps)?;
    let fee_per_unit = fee_for_notional(entry_price, config.execution.fee_bps)?;
    let unit_cost = add(entry_price, fee_per_unit)?;
    let affordable = div(config.starting_cash, unit_cost)?;
    let quantity = min_decimal(desired, min_decimal(capacity, affordable)?)?;
    if !quantity.is_positive() || cmp(mul(entry_price, quantity)?, config.minimum_notional)?.is_lt()
    {
        return Ok(Decimal::zero());
    }
    let entry_notional = mul(entry_price, quantity)?;
    let entry_fee = fee_for_notional(entry_notional, config.execution.fee_bps)?;
    let entry_cost = add(entry_notional, entry_fee)?;
    let exit_capacity = capacity_for_bar(last.volume, config.execution.max_participation_bps)?;
    let sold = min_decimal(quantity, exit_capacity)?;
    let remaining = sub(quantity, sold)?;
    let exit_price = adjusted_price(last.close, false, config.execution)?;
    let exit_notional = mul(exit_price, sold)?;
    let exit_fee = fee_for_notional(exit_notional, config.execution.fee_bps)?;
    let proceeds = sub(exit_notional, exit_fee)?;
    // Unsold remainder is marked at the same adjusted exit price as sold units
    // (no exit fee is charged on units that were not sold).
    let marked_remaining = mul(exit_price, remaining)?;
    let final_value = add(proceeds, marked_remaining)?;
    sub(final_value, entry_cost)
}

fn trade_totals(
    trades: &[CompletedTrade],
) -> Result<(usize, usize, Decimal, Decimal), BacktestError> {
    let mut wins = 0_usize;
    let mut losses = 0_usize;
    let mut gross_wins = Decimal::zero();
    let mut gross_losses = Decimal::zero();
    for trade in trades {
        match cmp(trade.net_pnl, Decimal::zero())? {
            Ordering::Greater => {
                wins += 1;
                gross_wins = add(gross_wins, trade.net_pnl)?;
            }
            Ordering::Less => {
                losses += 1;
                gross_losses = add(
                    gross_losses,
                    trade
                        .net_pnl
                        .checked_abs()
                        .ok_or(BacktestError::ArithmeticOverflow)?,
                )?;
            }
            Ordering::Equal => {}
        }
    }
    Ok((wins, losses, gross_wins, gross_losses))
}

fn build_experiment_id(
    dataset_hash: &str,
    config: BacktestConfig,
    start_ms: i64,
    end_ms: i64,
) -> String {
    let canonical = format!(
        "backtest-v1|{dataset_hash}|{}|{start_ms}|{end_ms}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        config.strategy.id(),
        config.starting_cash,
        config.position_notional,
        config.minimum_notional,
        config.execution.fee_bps,
        config.execution.half_spread_bps,
        config.execution.slippage_bps,
        config.execution.max_participation_bps,
        config.execution.tick_size,
        config.strategy_config.fast_ema_period,
        config.strategy_config.slow_ema_period,
        config.strategy_config.rsi_period,
        config.strategy_config.atr_period,
        config.strategy_config.bollinger_period,
        config.strategy_config.breakout_lookback,
        config.strategy_config.stop_atr_multiplier,
        config.strategy_config.reward_risk_multiple,
        config.strategy_config.breakout_volume_multiple,
        config.strategy_config.candidate_ttl_ms,
        config.strategy_config.max_snapshot_age_ms,
        config.strategy_config.bar_interval_ms,
        config.strategy_config.max_bar_age_intervals,
    );
    let hash = Sha256::digest(canonical.as_bytes());
    let mut output = String::with_capacity(64);
    for byte in hash {
        let _ = std::fmt::Write::write_fmt(&mut output, format_args!("{byte:02x}"));
    }
    output
}

fn decimal(value: i128) -> Result<Decimal, BacktestError> {
    Decimal::new(value, 0).map_err(|_| BacktestError::ArithmeticOverflow)
}
fn add(left: Decimal, right: Decimal) -> Result<Decimal, BacktestError> {
    left.checked_add(right)
        .ok_or(BacktestError::ArithmeticOverflow)
}
fn sub(left: Decimal, right: Decimal) -> Result<Decimal, BacktestError> {
    left.checked_sub(right)
        .ok_or(BacktestError::ArithmeticOverflow)
}
fn mul(left: Decimal, right: Decimal) -> Result<Decimal, BacktestError> {
    left.checked_mul_to_scale(right, OUTPUT_SCALE)
        .ok_or(BacktestError::ArithmeticOverflow)
}
fn div(left: Decimal, right: Decimal) -> Result<Decimal, BacktestError> {
    left.checked_div_to_scale(right, OUTPUT_SCALE)
        .ok_or(BacktestError::ArithmeticOverflow)
}
fn cmp(left: Decimal, right: Decimal) -> Result<Ordering, BacktestError> {
    left.checked_cmp(right)
        .ok_or(BacktestError::ArithmeticOverflow)
}
fn min_decimal(left: Decimal, right: Decimal) -> Result<Decimal, BacktestError> {
    if cmp(left, right)?.is_le() {
        Ok(left)
    } else {
        Ok(right)
    }
}
fn pow10(power: u32) -> Result<i128, BacktestError> {
    let mut value = 1_i128;
    for _ in 0..power {
        value = value
            .checked_mul(10)
            .ok_or(BacktestError::ArithmeticOverflow)?;
    }
    Ok(value)
}

/// Stable, line-oriented export for archival and byte-for-byte comparison.
/// It contains no wall-clock generation time or nondeterministic map ordering.
pub fn render_report_text(report: &BacktestReport) -> String {
    let mut output = String::new();
    let _ = writeln!(&mut output, "schema=backtest-report-v1");
    let _ = writeln!(&mut output, "experiment_id={}", report.experiment_id);
    let _ = writeln!(
        &mut output,
        "dataset_schema_version={}",
        report.dataset.schema_version()
    );
    let _ = writeln!(&mut output, "dataset_id={}", report.dataset.dataset_id());
    let _ = writeln!(&mut output, "dataset_sha256={}", report.dataset.sha256());
    let _ = writeln!(
        &mut output,
        "instrument={}",
        report.dataset.instrument().symbol()
    );
    let _ = writeln!(
        &mut output,
        "bar_interval_ms={}",
        report.dataset.bar_interval_ms()
    );
    let _ = writeln!(&mut output, "bar_count={}", report.dataset.bar_count());
    let _ = writeln!(&mut output, "strategy={}", report.strategy_id);
    let _ = writeln!(&mut output, "strategy_version={}", report.strategy_version);
    let _ = writeln!(
        &mut output,
        "evaluation_start_ms={}",
        report.evaluation_start_ms
    );
    let _ = writeln!(
        &mut output,
        "evaluation_end_ms={}",
        report.evaluation_end_ms
    );
    let _ = writeln!(&mut output, "fee_bps_per_side={}", report.execution.fee_bps);
    let _ = writeln!(
        &mut output,
        "half_spread_bps_per_side={}",
        report.execution.half_spread_bps
    );
    let _ = writeln!(
        &mut output,
        "slippage_bps_per_side={}",
        report.execution.slippage_bps
    );
    let _ = writeln!(
        &mut output,
        "max_participation_bps={}",
        report.execution.max_participation_bps
    );
    let _ = writeln!(&mut output, "tick_size={}", report.execution.tick_size);
    let config = report.config;
    let _ = writeln!(
        &mut output,
        "configured_position_notional={}",
        config.position_notional
    );
    let _ = writeln!(&mut output, "minimum_notional={}", config.minimum_notional);
    let _ = writeln!(
        &mut output,
        "strategy_fast_ema_period={}",
        config.strategy_config.fast_ema_period
    );
    let _ = writeln!(
        &mut output,
        "strategy_slow_ema_period={}",
        config.strategy_config.slow_ema_period
    );
    let _ = writeln!(
        &mut output,
        "strategy_rsi_period={}",
        config.strategy_config.rsi_period
    );
    let _ = writeln!(
        &mut output,
        "strategy_atr_period={}",
        config.strategy_config.atr_period
    );
    let _ = writeln!(
        &mut output,
        "strategy_bollinger_period={}",
        config.strategy_config.bollinger_period
    );
    let _ = writeln!(
        &mut output,
        "strategy_breakout_lookback={}",
        config.strategy_config.breakout_lookback
    );
    let _ = writeln!(
        &mut output,
        "strategy_stop_atr_multiplier={}",
        config.strategy_config.stop_atr_multiplier
    );
    let _ = writeln!(
        &mut output,
        "strategy_reward_risk_multiple={}",
        config.strategy_config.reward_risk_multiple
    );
    let _ = writeln!(
        &mut output,
        "strategy_breakout_volume_multiple={}",
        config.strategy_config.breakout_volume_multiple
    );
    let _ = writeln!(
        &mut output,
        "candidate_ttl_ms={}",
        config.strategy_config.candidate_ttl_ms
    );
    let _ = writeln!(
        &mut output,
        "max_snapshot_age_ms={}",
        config.strategy_config.max_snapshot_age_ms
    );
    let _ = writeln!(
        &mut output,
        "strategy_bar_interval_ms={}",
        config.strategy_config.bar_interval_ms
    );
    let _ = writeln!(
        &mut output,
        "max_bar_age_intervals={}",
        config.strategy_config.max_bar_age_intervals
    );
    let metrics = &report.metrics;
    let _ = writeln!(&mut output, "starting_cash={}", metrics.starting_cash);
    let _ = writeln!(&mut output, "final_cash={}", metrics.final_cash);
    let _ = writeln!(&mut output, "final_equity={}", metrics.final_equity);
    let _ = writeln!(&mut output, "total_net_pnl={}", metrics.total_net_pnl);
    let _ = writeln!(&mut output, "realized_net_pnl={}", metrics.realized_net_pnl);
    let _ = writeln!(
        &mut output,
        "buy_and_hold_net_pnl={}",
        metrics.buy_and_hold_net_pnl
    );
    let _ = writeln!(&mut output, "total_return_bps={}", metrics.total_return_bps);
    let _ = writeln!(&mut output, "max_drawdown_bps={}", metrics.max_drawdown_bps);
    let _ = writeln!(&mut output, "win_rate_bps={}", metrics.win_rate_bps);
    let _ = writeln!(
        &mut output,
        "profit_factor={}",
        metrics
            .profit_factor
            .map_or_else(|| "undefined".to_owned(), |value| value.to_string(),)
    );
    let _ = writeln!(&mut output, "fees_paid={}", metrics.fees_paid);
    let _ = writeln!(&mut output, "completed_trades={}", metrics.completed_trades);
    let _ = writeln!(&mut output, "winning_trades={}", metrics.winning_trades);
    let _ = writeln!(&mut output, "losing_trades={}", metrics.losing_trades);
    let _ = writeln!(&mut output, "unfilled_orders={}", metrics.unfilled_orders);
    let _ = writeln!(
        &mut output,
        "partial_entry_fills={}",
        metrics.partial_entry_fills
    );

    for trade in &report.completed_trades {
        let _ = writeln!(
            &mut output,
            "trade={},{},{},{},{},{},{},{},{},{:?},{}",
            trade.candidate_id,
            trade.entry_bar_timestamp_ms,
            trade.exit_bar_timestamp_ms,
            trade.quantity,
            trade.average_entry_price,
            trade.average_exit_price,
            trade.gross_pnl,
            trade.fees_paid,
            trade.net_pnl,
            trade.exit_reason as u8,
            report.strategy_version,
        );
    }
    for fill in &report.fills {
        let _ = writeln!(
            &mut output,
            "fill={},{:?},{:?},{:?},{},{},{},{}",
            fill.bar_timestamp_ms,
            fill.phase,
            fill.side,
            fill.reason,
            fill.quantity,
            fill.price,
            fill.fee_paid,
            report.strategy_id,
        );
    }
    for order in &report.order_outcomes {
        let _ = writeln!(
            &mut output,
            "order={},{},{},{},{}",
            order.candidate_id,
            order.bar_timestamp_ms,
            order.requested_quantity,
            order.filled_quantity,
            order
                .unfilled_reason
                .map_or_else(|| "none".to_owned(), |reason| format!("{reason:?}"),),
        );
    }
    for point in &report.equity_curve {
        let _ = writeln!(
            &mut output,
            "equity={},{}",
            point.bar_timestamp_ms, point.equity
        );
    }
    if let Some(position) = &report.open_position {
        let _ = writeln!(
            &mut output,
            "open_position={},{},{},{},{},{:?},{}",
            position.candidate_id,
            position.remaining_quantity,
            position.average_entry_price,
            position.stop,
            position.target,
            position.pending_exit,
            position.gross_unrealized_pnl_at_close,
        );
    }
    output
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{
        BacktestConfig, BacktestReport, CompletedTrade, ExecutionModel, ExitReason, FillPhase,
        FillReason, FillSide, SimulatedFill, UnfilledReason, capacity_for_bar, fee_for_notional,
        round_to_tick, run_backtest, run_backtest_segment, run_parameter_sensitivity,
        run_walk_forward,
    };
    use crate::{FrozenDataset, parse_ohlcv_csv};
    use std::str::FromStr;
    use trading_domain::{Decimal, InstrumentId, Venue};
    use trading_strategy::{BaselineStrategy, StrategyConfig};

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("fixture decimal")
    }

    fn dataset() -> FrozenDataset {
        // Earlier bars are deliberately range-bound. The final close makes a
        // breakout; the following bar opens at the same boundary timestamp.
        let mut rows = String::from("timestamp_ms,open,high,low,close,volume\n");
        for index in 1_i64..=60 {
            let close = if index == 60 {
                "110"
            } else {
                match index % 4 {
                    0 => "100",
                    1 => "101",
                    2 => "102",
                    _ => "103",
                }
            };
            let open = if index == 60 { "103" } else { close };
            let high = if index == 60 { "111" } else { "104" };
            let low = if index == 60 { "102" } else { "99" };
            let volume = if index == 60 { "30" } else { "10" };
            rows.push_str(&format!(
                "{},{},{},{},{},{}\n",
                index * 60_000,
                open,
                high,
                low,
                close,
                volume,
            ));
        }
        // Allow a post-signal candle for next-open execution.
        rows.push_str("3660000,110,116,109,115,100\n");
        let bars = parse_ohlcv_csv(&rows).expect("fixture csv");
        FrozenDataset::freeze(
            "breakout-fixture",
            InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD").expect("instrument"),
            60_000,
            bars,
        )
        .expect("dataset")
    }

    fn config() -> BacktestConfig {
        let strategy_config = StrategyConfig {
            bar_interval_ms: 60_000,
            ..StrategyConfig::default()
        };
        BacktestConfig {
            strategy: BaselineStrategy::Breakout,
            strategy_config,
            starting_cash: d("10000"),
            position_notional: d("100"),
            minimum_notional: d("5"),
            execution: ExecutionModel {
                fee_bps: 40,
                half_spread_bps: 5,
                slippage_bps: 5,
                max_participation_bps: 1_000,
                tick_size: d("0.01"),
            },
        }
    }

    #[test]
    fn replay_is_deterministic_and_enters_only_at_the_next_open() {
        let data = dataset();
        let first = run_backtest(&data, config()).expect("run");
        let second = run_backtest(&data, config()).expect("run");
        assert_eq!(first, second);
        assert_eq!(first.dataset.sha256(), data.manifest().sha256());
        assert_eq!(first.config, config());
        let first_export = super::render_report_text(&first);
        assert_eq!(first_export, super::render_report_text(&second));
        assert!(first_export.contains("strategy_fast_ema_period=12"));
        assert!(first_export.contains(&format!("dataset_sha256={}", data.manifest().sha256())));
        assert!(first.fills.iter().any(|fill| {
            fill.side == FillSide::Buy
                && fill.reason == FillReason::Entry
                && fill.phase == FillPhase::AtOpen
                && fill.bar_timestamp_ms == 3_660_000
        }));
    }

    #[test]
    fn stop_wins_when_both_levels_are_touched_in_one_candle() {
        let original = dataset();
        let mut bars = original.bars().to_vec();
        let last = bars.last_mut().expect("last fixture bar");
        last.high = d("1000");
        last.low = d("1");
        let collision = FrozenDataset::freeze(
            "stop-first-fixture",
            original.manifest().instrument().clone(),
            60_000,
            bars,
        )
        .expect("collision dataset");
        // The collision bar has an extreme range, so a small ATR multiplier
        // keeps the derived stop positive and both levels inside the candle.
        let mut collision_config = config();
        collision_config.strategy_config.stop_atr_multiplier = d("0.05");
        let result = run_backtest(&collision, collision_config).expect("run");
        assert_eq!(result.completed_trades[0].exit_reason, ExitReason::StopLoss);
        assert!(
            result
                .fills
                .iter()
                .any(|fill| fill.side == FillSide::Sell && fill.reason == FillReason::StopLoss)
        );
    }

    #[test]
    fn partial_entry_fill_is_recorded_without_rounding_up() {
        let data = dataset();
        let mut limited_capacity = config();
        limited_capacity.execution.max_participation_bps = 10;
        let report = run_backtest(&data, limited_capacity).expect("run");
        assert_eq!(report.metrics.partial_entry_fills, 1);
        let entry = report
            .fills
            .iter()
            .find(|fill| fill.side == FillSide::Buy && fill.reason == FillReason::Entry)
            .expect("entry fill");
        let order = report.order_outcomes.first().expect("entry order");
        assert!(
            entry
                .quantity
                .checked_cmp(order.requested_quantity)
                .expect("cmp")
                .is_lt()
        );
        assert_eq!(order.unfilled_reason, Some(UnfilledReason::PartialFill));
        assert_eq!(report.metrics.starting_cash, d("10000"));
    }

    #[test]
    fn walk_forward_uses_distinct_test_windows() {
        let strategy_config = StrategyConfig {
            bar_interval_ms: 60_000,
            ..StrategyConfig::default()
        };
        let mut cfg = config();
        cfg.strategy_config = strategy_config;
        let data = dataset();
        let reports = run_walk_forward(&data, cfg, 30, 10, 10).expect("walk forward");
        assert_eq!(reports.len(), 3);
        assert!(reports[0].evaluation_end_ms < reports[1].evaluation_start_ms);
        assert_ne!(reports[0].experiment_id, reports[1].experiment_id);
    }

    #[test]
    fn chronological_train_validation_test_segments_are_replayable_without_overlap() {
        let data = dataset();
        let split = crate::ChronologicalSplit::new(data.bars().len(), 6_000, 2_000)
            .expect("chronological split");
        let train = run_backtest_segment(&data, config(), split.train()).expect("train run");
        let validation =
            run_backtest_segment(&data, config(), split.validation()).expect("validation run");
        let test = run_backtest_segment(&data, config(), split.test()).expect("test run");
        assert!(train.evaluation_end_ms < validation.evaluation_start_ms);
        assert!(validation.evaluation_end_ms < test.evaluation_start_ms);
        assert_eq!(test.evaluation_end_ms, data.manifest().end_ms());
    }

    #[test]
    fn decimal_execution_primitives_preserve_tick_fee_and_capacity_rules() {
        assert_eq!(
            round_to_tick(d("100.001"), d("0.01"), true).expect("buy tick"),
            d("100.01")
        );
        assert_eq!(
            round_to_tick(d("100.009"), d("0.01"), false).expect("sell tick"),
            d("100.00")
        );
        assert_eq!(fee_for_notional(d("100"), 40).expect("fee"), d("0.4"));
        assert_eq!(capacity_for_bar(d("20"), 1_000).expect("capacity"), d("2"));
        for bps in [1_u16, 10, 100, 500, 1_000, 5_000, 10_000] {
            let cap = capacity_for_bar(d("123.456789"), bps).expect("capacity");
            assert!(cap.checked_cmp(d("123.456789")).expect("cmp").is_le());
        }
    }

    #[test]
    fn fully_closed_trade_reconciles_cash_fees_and_volume_capacity() {
        let original = dataset();
        let mut bars = original.bars().to_vec();
        let last = bars.last_mut().expect("last fixture bar");
        last.high = d("1000");
        last.low = d("1");
        let collision = FrozenDataset::freeze(
            "pnl-reconciliation-fixture",
            original.manifest().instrument().clone(),
            60_000,
            bars.clone(),
        )
        .expect("collision dataset");
        // The collision bar has an extreme range, so a small ATR multiplier
        // keeps the derived stop positive and the trade closable in-candle.
        let mut reconciliation_config = config();
        reconciliation_config.strategy_config.stop_atr_multiplier = d("0.05");
        let report = run_backtest(&collision, reconciliation_config).expect("run");
        assert!(report.open_position.is_none());

        let cash_delta = report
            .metrics
            .final_cash
            .checked_sub(report.metrics.starting_cash)
            .expect("cash delta");
        assert_eq!(cash_delta, report.metrics.realized_net_pnl);

        let fees_from_fills = report
            .fills
            .iter()
            .try_fold(Decimal::zero(), |total, fill| {
                total.checked_add(fill.fee_paid)
            })
            .expect("fill fees sum");
        assert_eq!(fees_from_fills, report.metrics.fees_paid);

        for bar in &bars {
            let capacity = capacity_for_bar(bar.volume, report.execution.max_participation_bps)
                .expect("bar capacity");
            let filled_in_bar = report
                .fills
                .iter()
                .filter(|fill| fill.bar_timestamp_ms == bar.timestamp_ms)
                .try_fold(Decimal::zero(), |total, fill| {
                    total.checked_add(fill.quantity)
                })
                .expect("bar fill sum");
            assert!(
                filled_in_bar
                    .checked_cmp(capacity)
                    .expect("capacity compare")
                    .is_le()
            );
        }
    }

    #[test]
    fn unfilled_orders_keep_their_reason() {
        let data = dataset();
        let mut cfg = config();
        cfg.execution.max_participation_bps = 1;
        cfg.minimum_notional = d("1000000");
        let report = run_backtest(&data, cfg).expect("run");
        assert!(!report.order_outcomes.is_empty());
        assert!(report.order_outcomes.iter().all(|outcome| {
            !outcome.filled_quantity.is_positive()
                && matches!(
                    outcome.unfilled_reason,
                    Some(UnfilledReason::BelowMinimumNotional) | Some(UnfilledReason::Expired)
                )
        }));
    }

    #[test]
    fn position_open_at_end_of_data_is_reported() {
        // The fixture entry fills on the post-signal bar and neither the stop
        // nor the target trades inside it, so the position is open at close.
        let report = run_backtest(&dataset(), config()).expect("run");
        let open = report.open_position.as_ref().expect("open position");
        assert!(open.remaining_quantity.is_positive());
        assert!(report.open_position.is_some());
    }

    fn prefix_fills(report: &BacktestReport, cutoff_ms: i64) -> Vec<SimulatedFill> {
        report
            .fills
            .iter()
            .filter(|fill| fill.bar_timestamp_ms <= cutoff_ms)
            .cloned()
            .collect()
    }

    fn prefix_trades(report: &BacktestReport, cutoff_ms: i64) -> Vec<CompletedTrade> {
        report
            .completed_trades
            .iter()
            .filter(|trade| trade.exit_bar_timestamp_ms <= cutoff_ms)
            .cloned()
            .collect()
    }

    #[test]
    fn replay_has_no_look_ahead_leakage() {
        // Perturbing every bar after a cutoff must not change any fill or
        // completed trade at or before that cutoff.
        let original = dataset();
        let bars = original.bars();
        let cutoff_index = 20_usize;
        let cutoff_ms = bars[cutoff_index].timestamp_ms;

        let mut future_rows = String::from("timestamp_ms,open,high,low,close,volume\n");
        for bar in &bars[..=cutoff_index] {
            future_rows.push_str(&format!(
                "{},{},{},{},{},{}\n",
                bar.timestamp_ms, bar.open, bar.high, bar.low, bar.close, bar.volume,
            ));
        }
        // Wild but valid candles after the cutoff: huge ranges, extreme prices.
        for (offset, bar) in bars[cutoff_index + 1..].iter().enumerate() {
            let step = i64::try_from(offset + 1).expect("offset");
            future_rows.push_str(&format!(
                "{},{},{},{},{},{}\n",
                bar.timestamp_ms,
                d("9000"),
                d("20000"),
                d("1"),
                d("5000"),
                d("1"),
            ));
            let _ = step;
        }
        let perturbed = FrozenDataset::freeze(
            "look-ahead-fixture",
            original.manifest().instrument().clone(),
            60_000,
            parse_ohlcv_csv(&future_rows).expect("fixture csv"),
        )
        .expect("perturbed dataset");

        let baseline = run_backtest(&original, config()).expect("baseline run");
        let leaked = run_backtest(&perturbed, config()).expect("perturbed run");

        assert_eq!(
            prefix_fills(&baseline, cutoff_ms),
            prefix_fills(&leaked, cutoff_ms)
        );
        assert_eq!(
            prefix_trades(&baseline, cutoff_ms),
            prefix_trades(&leaked, cutoff_ms)
        );
    }

    #[test]
    fn parameter_sensitivity_evaluates_each_configuration_independently() {
        let data = dataset();
        let mut faster = config();
        faster.strategy_config.fast_ema_period = 6;
        let mut slower = config();
        slower.strategy_config.fast_ema_period = 20;
        let reports = run_parameter_sensitivity(&data, &[config(), faster, slower])
            .expect("sensitivity runs");
        assert_eq!(reports.len(), 3);
        // Each report keeps its own configuration and a distinct experiment id.
        assert_ne!(reports[0].experiment_id, reports[1].experiment_id);
        assert_eq!(reports[1].config, faster);
        assert_eq!(reports[2].config, slower);
    }

    #[test]
    fn candidate_on_the_final_bar_is_recorded_as_expired() {
        let original = dataset();
        let mut bars = original.bars().to_vec();
        // Push the final close to trigger a fresh breakout signal on the last
        // evaluated bar so a candidate is created there.
        let last = bars.last_mut().expect("last bar");
        last.close = d("500");
        last.high = d("501");
        let data = FrozenDataset::freeze(
            "final-bar-candidate-fixture",
            original.manifest().instrument().clone(),
            60_000,
            bars,
        )
        .expect("dataset");
        let report = run_backtest(&data, config()).expect("run");
        assert!(
            report
                .order_outcomes
                .iter()
                .any(|outcome| outcome.unfilled_reason == Some(UnfilledReason::Expired)),
            "the unattempted final candidate must be recorded as expired"
        );
    }
}
