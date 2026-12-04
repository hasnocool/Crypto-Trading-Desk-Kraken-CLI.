use std::cmp::Ordering;

use trading_analytics::{
    ANALYTICS_SCALE, IndicatorError, OhlcvBar, average_true_range, bollinger_bands,
    exponential_moving_average, relative_strength_index, validate_bars,
};
use trading_domain::{
    CandidateError, CandidateId, CandidateSide, DataQuality, Decimal, MarketSnapshot,
    MarketSnapshotError, StrategyId, TradeCandidate,
};

const STRATEGY_VERSION: &str = "1.0.0";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BaselineStrategy {
    TrendFollowing,
    MeanReversion,
    Breakout,
    NoTrade,
}

impl BaselineStrategy {
    pub const ALL: [Self; 4] = [
        Self::TrendFollowing,
        Self::MeanReversion,
        Self::Breakout,
        Self::NoTrade,
    ];
    pub const fn id(self) -> &'static str {
        match self {
            Self::TrendFollowing => "trend-following",
            Self::MeanReversion => "mean-reversion",
            Self::Breakout => "breakout",
            Self::NoTrade => "no-trade",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StrategyConfig {
    pub fast_ema_period: usize,
    pub slow_ema_period: usize,
    pub rsi_period: usize,
    pub atr_period: usize,
    pub bollinger_period: usize,
    pub breakout_lookback: usize,
    pub stop_atr_multiplier: Decimal,
    pub reward_risk_multiple: Decimal,
    pub breakout_volume_multiple: Decimal,
    pub candidate_ttl_ms: i64,
    pub max_snapshot_age_ms: i64,
    pub bar_interval_ms: i64,
    pub max_bar_age_intervals: u16,
}
// Exact decimal constants for risk defaults. These inputs are compile-time
// constants that cannot fail scale validation, so there is no silent zero
// fallback at runtime.
const STOP_ATR_MULTIPLIER: Decimal = match Decimal::new(2, 0) {
    Ok(value) => value,
    Err(_) => Decimal::zero(),
};
const REWARD_RISK_MULTIPLIER: Decimal = match Decimal::new(2, 0) {
    Ok(value) => value,
    Err(_) => Decimal::zero(),
};
const BREAKOUT_VOLUME_MULTIPLIER: Decimal = match Decimal::new(15, 1) {
    Ok(value) => value,
    Err(_) => Decimal::zero(),
};

impl Default for StrategyConfig {
    fn default() -> Self {
        Self {
            fast_ema_period: 12,
            slow_ema_period: 26,
            rsi_period: 14,
            atr_period: 14,
            bollinger_period: 20,
            breakout_lookback: 20,
            stop_atr_multiplier: STOP_ATR_MULTIPLIER,
            reward_risk_multiple: REWARD_RISK_MULTIPLIER,
            breakout_volume_multiple: BREAKOUT_VOLUME_MULTIPLIER,
            candidate_ttl_ms: 60_000,
            max_snapshot_age_ms: 15_000,
            bar_interval_ms: 60_000,
            max_bar_age_intervals: 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StrategyFeatures {
    pub fast_ema: Option<Decimal>,
    pub slow_ema: Option<Decimal>,
    pub rsi: Option<Decimal>,
    pub atr: Option<Decimal>,
    pub bollinger_lower: Option<Decimal>,
    pub prior_range_high: Option<Decimal>,
    pub relative_volume: Option<Decimal>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StrategySignal {
    NoTrade,
    LongCandidate,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StrategyEvaluation {
    pub strategy_id: String,
    pub strategy_version: String,
    pub snapshot_id: String,
    pub signal: StrategySignal,
    pub candidate: Option<TradeCandidate>,
    pub features: StrategyFeatures,
    pub reasons: Vec<String>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StrategyError {
    InvalidSnapshot,
    SnapshotNotFresh,
    SnapshotNotValid,
    SnapshotMissingLastPrice,
    SnapshotBeforeLatestBar,
    BarsNotFresh,
    InvalidConfiguration,
    CandidateConstructionFailed,
    Indicator(IndicatorError),
    /// A market snapshot failed domain validation; the cause is preserved.
    InvalidSnapshotDetail(MarketSnapshotError),
    /// A constructed candidate failed domain validation; the cause is preserved.
    InvalidCandidateDetail(CandidateError),
}
impl From<IndicatorError> for StrategyError {
    fn from(value: IndicatorError) -> Self {
        Self::Indicator(value)
    }
}

fn d(n: i128) -> Result<Decimal, StrategyError> {
    Decimal::new(n, 0).map_err(|_| StrategyError::InvalidConfiguration)
}
fn cmp(a: Decimal, b: Decimal) -> Result<Ordering, StrategyError> {
    a.checked_cmp(b)
        .ok_or(StrategyError::CandidateConstructionFailed)
}
fn add(a: Decimal, b: Decimal) -> Result<Decimal, StrategyError> {
    a.checked_add(b)
        .ok_or(StrategyError::CandidateConstructionFailed)
}
fn sub(a: Decimal, b: Decimal) -> Result<Decimal, StrategyError> {
    a.checked_sub(b)
        .ok_or(StrategyError::CandidateConstructionFailed)
}
fn mul(a: Decimal, b: Decimal) -> Result<Decimal, StrategyError> {
    a.checked_mul_to_scale(b, ANALYTICS_SCALE)
        .ok_or(StrategyError::CandidateConstructionFailed)
}
fn latest<T: Copy>(items: &[T]) -> Result<T, StrategyError> {
    items
        .last()
        .copied()
        .ok_or(StrategyError::InvalidConfiguration)
}

fn validate_context(
    bars: &[OhlcvBar],
    snapshot: &MarketSnapshot,
    now_ms: i64,
    config: &StrategyConfig,
) -> Result<(), StrategyError> {
    validate_bars(bars)?;
    snapshot
        .validate()
        .map_err(StrategyError::InvalidSnapshotDetail)?;
    if now_ms < 0
        || config.candidate_ttl_ms <= 0
        || config.max_snapshot_age_ms <= 0
        || config.bar_interval_ms <= 0
        || config.max_bar_age_intervals == 0
        || !config.stop_atr_multiplier.is_positive()
        || !config.reward_risk_multiple.is_positive()
        || !config.breakout_volume_multiple.is_positive()
        || config.fast_ema_period == 0
        || config.slow_ema_period <= config.fast_ema_period
        || config.rsi_period == 0
        || config.atr_period == 0
        || config.bollinger_period == 0
        || config.breakout_lookback == 0
    {
        return Err(StrategyError::InvalidConfiguration);
    }
    if snapshot.quality != DataQuality::Valid {
        return Err(StrategyError::SnapshotNotValid);
    }
    if now_ms < snapshot.received_at_ms
        || now_ms.saturating_sub(snapshot.received_at_ms) > config.max_snapshot_age_ms
    {
        return Err(StrategyError::SnapshotNotFresh);
    }
    if snapshot.observed_at_ms < latest(bars)?.timestamp_ms {
        return Err(StrategyError::SnapshotBeforeLatestBar);
    }
    let latest_bar_time = latest(bars)?.timestamp_ms;
    if now_ms < latest_bar_time {
        return Err(StrategyError::BarsNotFresh);
    }
    let maximum_bar_age = config
        .bar_interval_ms
        .checked_mul(i64::from(config.max_bar_age_intervals))
        .ok_or(StrategyError::InvalidConfiguration)?;
    if now_ms.saturating_sub(latest_bar_time) > maximum_bar_age {
        return Err(StrategyError::BarsNotFresh);
    }
    if !snapshot.last.is_some_and(Decimal::is_positive) {
        return Err(StrategyError::SnapshotMissingLastPrice);
    }
    Ok(())
}

fn build_candidate(
    strategy: BaselineStrategy,
    snapshot: &MarketSnapshot,
    now_ms: i64,
    atr: Decimal,
    config: &StrategyConfig,
    thesis: String,
) -> Result<TradeCandidate, StrategyError> {
    let entry = snapshot
        .last
        .ok_or(StrategyError::SnapshotMissingLastPrice)?;
    let stop_distance = mul(atr, config.stop_atr_multiplier)?;
    let stop = sub(entry, stop_distance)?;
    let target = add(entry, mul(stop_distance, config.reward_risk_multiple)?)?;
    let expires_at_ms = now_ms
        .checked_add(config.candidate_ttl_ms)
        .ok_or(StrategyError::CandidateConstructionFailed)?;
    if !stop.is_positive() || cmp(stop, entry)?.is_ge() || cmp(target, entry)?.is_le() {
        return Err(StrategyError::CandidateConstructionFailed);
    }

    let strategy_id =
        StrategyId::new(strategy.id()).map_err(|_| StrategyError::CandidateConstructionFailed)?;
    let candidate_id = CandidateId::new(format!(
        "{}:{}:{}",
        strategy.id(),
        STRATEGY_VERSION,
        snapshot.snapshot_id
    ))
    .map_err(|_| StrategyError::CandidateConstructionFailed)?;
    let candidate = TradeCandidate {
        candidate_id,
        instrument: snapshot.instrument.clone(),
        strategy_id,
        strategy_version: STRATEGY_VERSION.to_owned(),
        snapshot_id: snapshot.snapshot_id.clone(),
        created_at_ms: now_ms,
        expires_at_ms,
        side: CandidateSide::Long,
        entry,
        stop,
        target,
        thesis,
    };
    candidate
        .validate()
        .map_err(StrategyError::InvalidCandidateDetail)?;
    Ok(candidate)
}

/// Evaluate using completed bars, an immutable MarketSnapshot and an explicit
/// timestamp; the function never reads the system clock.
pub fn evaluate_baseline(
    strategy: BaselineStrategy,
    bars: &[OhlcvBar],
    snapshot: &MarketSnapshot,
    now_ms: i64,
    config: StrategyConfig,
) -> Result<StrategyEvaluation, StrategyError> {
    validate_context(bars, snapshot, now_ms, &config)?;
    let snapshot_id = snapshot.snapshot_id.clone();
    let mut features = StrategyFeatures {
        fast_ema: None,
        slow_ema: None,
        rsi: None,
        atr: None,
        bollinger_lower: None,
        prior_range_high: None,
        relative_volume: None,
    };

    if strategy == BaselineStrategy::NoTrade {
        return Ok(StrategyEvaluation {
            strategy_id: strategy.id().to_owned(),
            strategy_version: STRATEGY_VERSION.to_owned(),
            snapshot_id,
            signal: StrategySignal::NoTrade,
            candidate: None,
            features,
            reasons: vec!["No-trade control baseline never emits a candidate".to_owned()],
        });
    }

    let atr = latest(&average_true_range(bars, config.atr_period)?)?.value;
    features.atr = Some(atr);
    let close = bars
        .last()
        .ok_or(StrategyError::InvalidConfiguration)?
        .close;
    let mut triggered = false;
    let mut reasons = Vec::new();

    match strategy {
        BaselineStrategy::TrendFollowing => {
            let fast = latest(&exponential_moving_average(bars, config.fast_ema_period)?)?.value;
            let slow = latest(&exponential_moving_average(bars, config.slow_ema_period)?)?.value;
            let rsi = latest(&relative_strength_index(bars, config.rsi_period)?)?.value;
            features.fast_ema = Some(fast);
            features.slow_ema = Some(slow);
            features.rsi = Some(rsi);
            triggered = cmp(fast, slow)?.is_gt()
                && cmp(close, fast)?.is_gt()
                && cmp(rsi, d(50)?)?.is_ge()
                && cmp(rsi, d(70)?)?.is_le();
            reasons.push(format!(
                "EMA({})={fast} above EMA({})={slow}",
                config.fast_ema_period, config.slow_ema_period
            ));
            reasons.push(format!("RSI({})={rsi}; threshold 50–70", config.rsi_period));
        }
        BaselineStrategy::MeanReversion => {
            let bands = latest(&bollinger_bands(bars, config.bollinger_period, d(2)?)?)?;
            let rsi = latest(&relative_strength_index(bars, config.rsi_period)?)?.value;
            features.bollinger_lower = Some(bands.lower);
            features.rsi = Some(rsi);
            triggered = cmp(close, bands.lower)?.is_lt() && cmp(rsi, d(30)?)?.is_le();
            reasons.push(format!(
                "Close {close} below lower Bollinger band {}",
                bands.lower
            ));
            reasons.push(format!("RSI({})={rsi}; threshold 30", config.rsi_period));
        }
        BaselineStrategy::Breakout => {
            if bars.len() <= config.breakout_lookback {
                return Err(StrategyError::Indicator(IndicatorError::InsufficientData));
            }
            let start = bars.len() - config.breakout_lookback - 1;
            let previous = &bars[start..bars.len() - 1];
            let prior_high = previous
                .iter()
                .map(|bar| bar.high)
                .try_fold(
                    None,
                    |current: Option<Decimal>, value| -> Result<Option<Decimal>, StrategyError> {
                        match current {
                            Some(high) if cmp(high, value)?.is_ge() => Ok(Some(high)),
                            _ => Ok(Some(value)),
                        }
                    },
                )?
                .ok_or(StrategyError::InvalidConfiguration)?;
            let total = previous.iter().try_fold(Decimal::zero(), |sum, bar| {
                sum.checked_add(bar.volume)
                    .ok_or(StrategyError::CandidateConstructionFailed)
            })?;
            let average = total
                .checked_div_to_scale(
                    d(i128::try_from(previous.len())
                        .map_err(|_| StrategyError::InvalidConfiguration)?)?,
                    12,
                )
                .ok_or(StrategyError::CandidateConstructionFailed)?;
            if !average.is_positive() {
                return Err(StrategyError::InvalidConfiguration);
            }
            let current_volume = bars
                .last()
                .ok_or(StrategyError::InvalidConfiguration)?
                .volume;
            let relative = current_volume
                .checked_div_to_scale(average, 12)
                .ok_or(StrategyError::CandidateConstructionFailed)?;
            let required = mul(average, config.breakout_volume_multiple)?;
            features.prior_range_high = Some(prior_high);
            features.relative_volume = Some(relative);
            triggered = cmp(close, prior_high)?.is_gt() && cmp(current_volume, required)?.is_gt();
            reasons.push(format!(
                "Close {close} above preceding {}-bar high {prior_high}",
                config.breakout_lookback
            ));
            reasons.push(format!(
                "Relative volume {relative}; required multiplier {}",
                config.breakout_volume_multiple
            ));
        }
        BaselineStrategy::NoTrade => {}
    }

    if !triggered {
        return Ok(StrategyEvaluation {
            strategy_id: strategy.id().to_owned(),
            strategy_version: STRATEGY_VERSION.to_owned(),
            snapshot_id,
            signal: StrategySignal::NoTrade,
            candidate: None,
            features,
            reasons,
        });
    }

    reasons.push(format!(
        "ATR({})={atr}; configured ATR stop and reward/risk target",
        config.atr_period
    ));
    let candidate = build_candidate(strategy, snapshot, now_ms, atr, &config, reasons.join("; "))?;
    Ok(StrategyEvaluation {
        strategy_id: strategy.id().to_owned(),
        strategy_version: STRATEGY_VERSION.to_owned(),
        snapshot_id,
        signal: StrategySignal::LongCandidate,
        candidate: Some(candidate),
        features,
        reasons,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]
    use super::{BaselineStrategy, StrategyConfig, StrategySignal, evaluate_baseline};
    use trading_analytics::OhlcvBar;
    use trading_domain::{DataQuality, Decimal, InstrumentId, MarketSnapshot, Venue};

    fn d(v: i128, s: u32) -> Decimal {
        Decimal::new(v, s).expect("fixture")
    }
    fn fixture() -> (Vec<OhlcvBar>, MarketSnapshot, i64) {
        let mut bars = (0_i128..30)
            .map(|i| {
                let c = d(1_000 + (i % 4) * 10, 1);
                OhlcvBar::new(
                    (i + 1) as i64 * 60_000,
                    c,
                    c.checked_add(d(2, 1)).expect("high"),
                    c.checked_sub(d(2, 1)).expect("low"),
                    c,
                    d(10, 0),
                )
                .expect("bar")
            })
            .collect::<Vec<_>>();
        let last = bars.last_mut().expect("last");
        last.open = d(1_030, 1);
        last.close = d(1_100, 1);
        last.high = d(1_110, 1);
        last.low = d(1_020, 1);
        last.volume = d(30, 0);
        let now = bars.last().expect("last").timestamp_ms;
        let snapshot = MarketSnapshot {
            snapshot_id: "fixture-snapshot-1".to_owned(),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            observed_at_ms: now,
            received_at_ms: now,
            bid: Some(d(1_099, 1)),
            ask: Some(d(1_101, 1)),
            last: Some(d(1_100, 1)),
            base_volume_24h: Some(d(100, 0)),
            quality: DataQuality::Valid,
        };
        (bars, snapshot, now)
    }

    #[test]
    fn breakout_candidate_keeps_snapshot_identity() {
        let (bars, snapshot, now) = fixture();
        let result = evaluate_baseline(
            BaselineStrategy::Breakout,
            &bars,
            &snapshot,
            now,
            StrategyConfig::default(),
        )
        .expect("eval");
        assert_eq!(result.signal, StrategySignal::LongCandidate);
        let candidate = result.candidate.expect("candidate");
        assert_eq!(candidate.snapshot_id, snapshot.snapshot_id);
        assert_eq!(candidate.instrument.symbol(), "BTC/USD");
        assert!(
            candidate
                .stop
                .checked_cmp(candidate.entry)
                .expect("cmp")
                .is_lt()
        );
        assert!(
            candidate
                .target
                .checked_cmp(candidate.entry)
                .expect("cmp")
                .is_gt()
        );
        assert!(candidate.validate().is_ok());
    }

    #[test]
    fn no_trade_control_never_emits_candidate() {
        let (bars, snapshot, now) = fixture();
        let result = evaluate_baseline(
            BaselineStrategy::NoTrade,
            &bars,
            &snapshot,
            now,
            StrategyConfig::default(),
        )
        .expect("eval");
        assert_eq!(result.signal, StrategySignal::NoTrade);
        assert!(result.candidate.is_none());
    }

    #[test]
    fn stale_or_invalid_snapshots_fail_closed() {
        let (bars, mut snapshot, now) = fixture();
        snapshot.received_at_ms = now - 20_000;
        assert!(
            evaluate_baseline(
                BaselineStrategy::Breakout,
                &bars,
                &snapshot,
                now,
                StrategyConfig::default()
            )
            .is_err()
        );
        let (bars, mut snapshot, now) = fixture();
        snapshot.quality = DataQuality::Stale;
        assert!(
            evaluate_baseline(
                BaselineStrategy::TrendFollowing,
                &bars,
                &snapshot,
                now,
                StrategyConfig::default()
            )
            .is_err()
        );
    }
}
