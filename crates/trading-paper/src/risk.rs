use trading_domain::{
    AuthorizedPaperOrder, DataQuality, Decimal, MarketSnapshot, RiskDecision, RiskDecisionKind,
    RiskLimits, TradeCandidate,
};

use crate::PaperLedger;

const SCALE: u32 = 12;
const BPS: i128 = 10_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExecutionAssumptions {
    /// Commission per side, in basis points of quote notional.
    pub fee_bps: u16,
    /// Adverse half-spread applied to the midpoint reference price.
    pub half_spread_bps: u16,
    /// Additional adverse slippage applied to the midpoint reference price.
    pub slippage_bps: u16,
    /// Venue price increment. Buy limits round down; simulated buy fills round up.
    pub tick_size: Decimal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PaperConfig {
    pub risk_limits: RiskLimits,
    pub execution: ExecutionAssumptions,
    pub minimum_notional: Decimal,
    pub max_snapshot_age_ms: i64,
    pub max_spread_bps: u16,
}

impl PaperConfig {
    pub fn validate(self) -> Result<Self, RiskConfigError> {
        self.risk_limits
            .validate()
            .map_err(|_| RiskConfigError::InvalidRiskLimits)?;
        let costs = u32::from(self.execution.half_spread_bps)
            .checked_add(u32::from(self.execution.slippage_bps))
            .ok_or(RiskConfigError::InvalidExecutionAssumptions)?;
        if !self.execution.tick_size.is_positive()
            || !self.minimum_notional.is_positive()
            || self.execution.fee_bps > 10_000
            || costs >= 10_000
            || self.max_snapshot_age_ms <= 0
            || self.max_spread_bps == 0
            || self.max_spread_bps > 10_000
        {
            return Err(RiskConfigError::InvalidExecutionAssumptions);
        }
        Ok(self)
    }
}

impl Default for PaperConfig {
    fn default() -> Self {
        Self {
            risk_limits: RiskLimits {
                max_trade_risk_bps: 100,
                max_open_risk_bps: 500,
                daily_loss_limit_bps: 300,
                max_single_asset_notional_bps: 2_500,
                max_positions: 4,
            },
            execution: ExecutionAssumptions {
                fee_bps: 40,
                half_spread_bps: 10,
                slippage_bps: 10,
                tick_size: dec(1, 2),
            },
            minimum_notional: dec(5, 0),
            max_snapshot_age_ms: 15_000,
            max_spread_bps: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiskConfigError {
    InvalidRiskLimits,
    InvalidExecutionAssumptions,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiskRejection {
    InvalidCandidate,
    InvalidSnapshot,
    SnapshotNotValid,
    SnapshotTooOld,
    SnapshotFromFuture,
    InstrumentMismatch,
    SnapshotMismatch,
    CandidateNotYetActive,
    CandidateExpired,
    TradingPaused,
    TradingKilled,
    DailyLossLimit,
    MaximumPositions,
    InvalidTickPrice,
    SpreadTooWide,
    NoRiskBudget,
    OpenRiskLimit,
    AssetExposureLimit,
    InsufficientCash,
    BelowMinimumNotional,
    ArithmeticOverflow,
    OrderAuthorizationFailed,
}

impl RiskRejection {
    fn message(self) -> &'static str {
        match self {
            Self::InvalidCandidate => "candidate failed domain validation",
            Self::InvalidSnapshot => "market snapshot failed domain validation",
            Self::SnapshotNotValid => "market snapshot is not classified as valid",
            Self::SnapshotTooOld => "market snapshot exceeds the configured age limit",
            Self::SnapshotFromFuture => "market snapshot timestamp is in the future",
            Self::InstrumentMismatch => "candidate and snapshot instruments do not match",
            Self::SnapshotMismatch => "candidate references a different market snapshot",
            Self::CandidateNotYetActive => "candidate creation time is in the future",
            Self::CandidateExpired => "candidate has expired",
            Self::TradingPaused => "paper trading is paused",
            Self::TradingKilled => "paper trading kill switch is latched",
            Self::DailyLossLimit => "daily equity drawdown limit has been reached",
            Self::MaximumPositions => "maximum concurrent position count has been reached",
            Self::InvalidTickPrice => {
                "candidate entry cannot be represented at the configured tick size"
            }
            Self::SpreadTooWide => "quoted bid/ask spread exceeds the configured maximum",
            Self::NoRiskBudget => "no positive trade risk budget remains",
            Self::OpenRiskLimit => "open portfolio risk limit leaves no capacity",
            Self::AssetExposureLimit => "single-asset notional limit leaves no capacity",
            Self::InsufficientCash => "available quote cash cannot fund the minimum order",
            Self::BelowMinimumNotional => {
                "risk-sized order is below the configured minimum notional"
            }
            Self::ArithmeticOverflow => "checked decimal arithmetic failed",
            Self::OrderAuthorizationFailed => {
                "paper-order authorization contract rejected the request"
            }
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskSizing {
    pub equity: Decimal,
    pub risk_budget: Decimal,
    pub open_risk_before: Decimal,
    pub open_risk_after: Decimal,
    pub asset_notional_before: Decimal,
    pub asset_notional_after: Decimal,
    pub quantity: Decimal,
    pub limit_price: Decimal,
    pub notional: Decimal,
    pub estimated_entry_fee: Decimal,
}

/// Capability proving that this crate's deterministic risk engine approved one
/// exact candidate/order tuple. Its constructor is crate-private.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperRiskAuthorization {
    authorization: AuthorizedPaperOrder,
}

impl PaperRiskAuthorization {
    pub(crate) fn new(authorization: AuthorizedPaperOrder) -> Self {
        Self { authorization }
    }

    pub(crate) fn inner(&self) -> &AuthorizedPaperOrder {
        &self.authorization
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskAssessment {
    pub decision: RiskDecision,
    pub rejections: Vec<RiskRejection>,
    pub sizing: Option<RiskSizing>,
    pub authorization: Option<PaperRiskAuthorization>,
}

impl RiskAssessment {
    pub fn is_approved(&self) -> bool {
        self.authorization.is_some() && self.decision.kind == RiskDecisionKind::Approved
    }
}

pub struct RiskEngine {
    config: PaperConfig,
}

impl RiskEngine {
    pub fn new(config: PaperConfig) -> Result<Self, RiskConfigError> {
        Ok(Self {
            config: config.validate()?,
        })
    }

    pub const fn config(&self) -> PaperConfig {
        self.config
    }

    /// Pure, deterministic review. The caller supplies time and an immutable snapshot.
    /// This function never reads a clock, touches an exchange, or asks an agent to approve.
    pub fn review(
        &self,
        candidate: &TradeCandidate,
        snapshot: &MarketSnapshot,
        portfolio: &PaperLedger,
        now_ms: i64,
    ) -> RiskAssessment {
        let mut rejections = Vec::new();
        let mut add = |reason| {
            if !rejections.contains(&reason) {
                rejections.push(reason);
            }
        };

        if candidate.validate().is_err() {
            add(RiskRejection::InvalidCandidate);
        }
        if snapshot.validate().is_err() {
            add(RiskRejection::InvalidSnapshot);
        }
        if snapshot.quality != DataQuality::Valid {
            add(RiskRejection::SnapshotNotValid);
        }
        if candidate.instrument != snapshot.instrument {
            add(RiskRejection::InstrumentMismatch);
        }
        if candidate.snapshot_id != snapshot.snapshot_id {
            add(RiskRejection::SnapshotMismatch);
        }
        if now_ms < 0 || snapshot.observed_at_ms > now_ms || snapshot.received_at_ms > now_ms {
            add(RiskRejection::SnapshotFromFuture);
        } else if now_ms.saturating_sub(snapshot.observed_at_ms) > self.config.max_snapshot_age_ms {
            add(RiskRejection::SnapshotTooOld);
        }
        if now_ms < candidate.created_at_ms {
            add(RiskRejection::CandidateNotYetActive);
        }
        if now_ms >= candidate.expires_at_ms {
            add(RiskRejection::CandidateExpired);
        }
        if portfolio.is_killed() {
            add(RiskRejection::TradingKilled);
        } else if portfolio.is_paused() {
            add(RiskRejection::TradingPaused);
        }
        if !rejections.is_empty() {
            return rejected(candidate, rejections);
        }

        let (Some(bid), Some(ask)) = (snapshot.bid, snapshot.ask) else {
            return rejected(candidate, vec![RiskRejection::InvalidSnapshot]);
        };
        if !bid.is_positive()
            || !ask.is_positive()
            || ask.checked_cmp(bid).is_none_or(|v| v.is_lt())
        {
            return rejected(candidate, vec![RiskRejection::InvalidSnapshot]);
        }

        let Some(midpoint) = midpoint(bid, ask) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(spread) = ask.checked_sub(bid) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(spread_bps) = spread
            .checked_div_to_scale(midpoint, SCALE)
            .and_then(|v| v.checked_mul_to_scale(dec(BPS, 0), SCALE))
        else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        if spread_bps
            .checked_cmp(dec(i128::from(self.config.max_spread_bps), 0))
            .is_none_or(|value| value.is_gt())
        {
            return rejected(candidate, vec![RiskRejection::SpreadTooWide]);
        }

        let Some(limit_price) =
            round_down_to_tick(candidate.entry, self.config.execution.tick_size)
        else {
            return rejected(candidate, vec![RiskRejection::InvalidTickPrice]);
        };
        let Some(risk_per_unit) = limit_price.checked_sub(candidate.stop) else {
            return rejected(candidate, vec![RiskRejection::InvalidTickPrice]);
        };
        if !risk_per_unit.is_positive() {
            return rejected(candidate, vec![RiskRejection::InvalidTickPrice]);
        }

        let Some(equity) = portfolio.equity().ok().filter(|v| v.is_positive()) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(drawdown_bps) = portfolio.daily_drawdown_bps().ok() else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        if drawdown_bps >= self.config.risk_limits.daily_loss_limit_bps {
            return rejected(candidate, vec![RiskRejection::DailyLossLimit]);
        }
        if portfolio.active_position_count() >= usize::from(self.config.risk_limits.max_positions) {
            return rejected(candidate, vec![RiskRejection::MaximumPositions]);
        }

        let Some(risk_budget) = bps_of(equity, self.config.risk_limits.max_trade_risk_bps) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(open_risk_before) = portfolio.open_risk().ok() else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(max_open_risk) = bps_of(equity, self.config.risk_limits.max_open_risk_bps) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(open_risk_remaining) = max_open_risk.checked_sub(open_risk_before) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        if !open_risk_remaining.is_positive() {
            return rejected(candidate, vec![RiskRejection::OpenRiskLimit]);
        }

        let Some(asset_notional_before) =
            portfolio.asset_notional(snapshot.instrument.symbol()).ok()
        else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(max_asset_notional) = bps_of(
            equity,
            self.config.risk_limits.max_single_asset_notional_bps,
        ) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(asset_capacity) = max_asset_notional.checked_sub(asset_notional_before) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        if !asset_capacity.is_positive() {
            return rejected(candidate, vec![RiskRejection::AssetExposureLimit]);
        }

        let Some(risk_quantity) = div_floor_to_scale(risk_budget, risk_per_unit, SCALE) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(open_risk_quantity) =
            div_floor_to_scale(open_risk_remaining, risk_per_unit, SCALE)
        else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(asset_quantity) = div_floor_to_scale(asset_capacity, limit_price, SCALE) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let fee_factor = dec(BPS + i128::from(self.config.execution.fee_bps), 0);
        let Some(cost_per_unit) = limit_price
            .checked_mul_to_scale(fee_factor, SCALE)
            .and_then(|v| v.checked_div_to_scale(dec(BPS, 0), SCALE))
        else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(pending_notional) = portfolio.pending_buy_notional().ok() else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(pending_fee) = bps_ceil_of(pending_notional, self.config.execution.fee_bps) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(reserved_cash) = pending_notional.checked_add(pending_fee) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(available_cash) = portfolio.cash().checked_sub(reserved_cash) else {
            return rejected(candidate, vec![RiskRejection::InsufficientCash]);
        };
        if !available_cash.is_positive() {
            return rejected(candidate, vec![RiskRejection::InsufficientCash]);
        }
        let Some(cash_quantity) = div_floor_to_scale(available_cash, cost_per_unit, SCALE) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };

        let quantity = min_decimal([
            risk_quantity,
            open_risk_quantity,
            asset_quantity,
            cash_quantity,
        ]);
        if !quantity.is_positive() {
            let reason = if !portfolio.cash().is_positive() {
                RiskRejection::InsufficientCash
            } else {
                RiskRejection::NoRiskBudget
            };
            return rejected(candidate, vec![reason]);
        }
        let Some(notional) = mul(quantity, limit_price) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        if notional
            .checked_cmp(self.config.minimum_notional)
            .is_none_or(|v| v.is_lt())
        {
            return rejected(candidate, vec![RiskRejection::BelowMinimumNotional]);
        }
        let Some(estimated_entry_fee) = bps_ceil_of(notional, self.config.execution.fee_bps) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(new_risk) = mul(quantity, risk_per_unit) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(open_risk_after) = open_risk_before.checked_add(new_risk) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };
        let Some(asset_notional_after) = asset_notional_before.checked_add(notional) else {
            return rejected(candidate, vec![RiskRejection::ArithmeticOverflow]);
        };

        let sizing = RiskSizing {
            equity,
            risk_budget,
            open_risk_before,
            open_risk_after,
            asset_notional_before,
            asset_notional_after,
            quantity,
            limit_price,
            notional,
            estimated_entry_fee,
        };
        let decision = RiskDecision {
            candidate_id: candidate.candidate_id.clone(),
            kind: RiskDecisionKind::Approved,
            reasons: Vec::new(),
        };
        let authorization = AuthorizedPaperOrder::try_new(
            candidate,
            &decision,
            quantity,
            limit_price,
            candidate.candidate_id.as_str(),
        );
        match authorization {
            Ok(authorization) => RiskAssessment {
                decision,
                rejections: Vec::new(),
                sizing: Some(sizing),
                authorization: Some(PaperRiskAuthorization::new(authorization)),
            },
            Err(_) => rejected(candidate, vec![RiskRejection::OrderAuthorizationFailed]),
        }
    }
}

fn rejected(candidate: &TradeCandidate, rejections: Vec<RiskRejection>) -> RiskAssessment {
    let reasons = rejections
        .iter()
        .map(|value| value.message().to_owned())
        .collect();
    RiskAssessment {
        decision: RiskDecision {
            candidate_id: candidate.candidate_id.clone(),
            kind: RiskDecisionKind::Rejected,
            reasons,
        },
        rejections,
        sizing: None,
        authorization: None,
    }
}

fn dec(coefficient: i128, scale: u32) -> Decimal {
    match Decimal::new(coefficient, scale) {
        Ok(value) => value,
        Err(_) => Decimal::zero(),
    }
}

fn mul(left: Decimal, right: Decimal) -> Option<Decimal> {
    left.checked_mul_to_scale(right, SCALE)
}

fn bps_of(value: Decimal, bps: u32) -> Option<Decimal> {
    let scaled = mul(value, dec(i128::from(bps), 0))?;
    div_floor_to_scale(scaled, dec(BPS, 0), SCALE)
}

fn bps_ceil_of(value: Decimal, bps: u16) -> Option<Decimal> {
    let scaled = mul(value, dec(i128::from(bps), 0))?;
    let floor = div_floor_to_scale(scaled, dec(BPS, 0), SCALE)?;
    let represented = mul(floor, dec(BPS, 0))?;
    if represented.checked_cmp(scaled)?.is_lt() {
        floor.checked_add(dec(1, SCALE))
    } else {
        Some(floor)
    }
}

fn midpoint(bid: Decimal, ask: Decimal) -> Option<Decimal> {
    bid.checked_add(ask)?.checked_div_to_scale(dec(2, 0), SCALE)
}

fn div_floor_to_scale(
    numerator: Decimal,
    denominator: Decimal,
    output_scale: u32,
) -> Option<Decimal> {
    if numerator.coefficient() < 0
        || denominator.coefficient() <= 0
        || output_scale > Decimal::MAX_SCALE
    {
        return None;
    }
    if numerator.coefficient() == 0 {
        return Some(Decimal::zero());
    }
    let exponent = i64::from(denominator.scale())
        .checked_add(i64::from(output_scale))?
        .checked_sub(i64::from(numerator.scale()))?;
    let numerator = u128::try_from(numerator.coefficient()).ok()?;
    let denominator = u128::try_from(denominator.coefficient()).ok()?;
    let (scaled_numerator, scaled_denominator) = if exponent >= 0 {
        (
            numerator.checked_mul(pow10(u32::try_from(exponent).ok()?)?)?,
            denominator,
        )
    } else {
        (
            numerator,
            denominator.checked_mul(pow10(u32::try_from(exponent.checked_neg()?).ok()?)?)?,
        )
    };
    Decimal::new(
        i128::try_from(scaled_numerator / scaled_denominator).ok()?,
        output_scale,
    )
    .ok()
}

fn pow10(power: u32) -> Option<u128> {
    let mut result = 1_u128;
    for _ in 0..power {
        result = result.checked_mul(10)?;
    }
    Some(result)
}

fn min_decimal<const N: usize>(values: [Decimal; N]) -> Decimal {
    values
        .into_iter()
        .skip(1)
        .fold(values[0], |current, value| {
            if value
                .checked_cmp(current)
                .is_some_and(|ordering| ordering.is_lt())
            {
                value
            } else {
                current
            }
        })
}

fn round_down_to_tick(value: Decimal, tick: Decimal) -> Option<Decimal> {
    if !value.is_positive() || !tick.is_positive() {
        return None;
    }
    let units = value.checked_div_to_scale(tick, 0)?;
    let mut rounded = units.checked_mul_to_scale(tick, SCALE)?;
    if rounded.checked_cmp(value)?.is_gt() {
        rounded = units
            .checked_sub(dec(1, 0))?
            .checked_mul_to_scale(tick, SCALE)?;
    }
    (rounded.is_positive()).then_some(rounded)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{ExecutionAssumptions, PaperConfig, RiskEngine, RiskLimits, RiskRejection, mul};
    use crate::PaperLedger;
    use std::str::FromStr;
    use trading_domain::{
        CandidateId, CandidateSide, DataQuality, Decimal, InstrumentId, MarketSnapshot, StrategyId,
        TradeCandidate, Venue,
    };

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("valid decimal fixture")
    }

    fn candidate() -> TradeCandidate {
        TradeCandidate {
            candidate_id: CandidateId::new("candidate-1").expect("candidate id"),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            strategy_id: StrategyId::new("breakout").expect("strategy"),
            strategy_version: "1.0.0".to_owned(),
            snapshot_id: "snapshot-1".to_owned(),
            created_at_ms: 1_000,
            expires_at_ms: 20_000,
            side: CandidateSide::Long,
            entry: d("100"),
            stop: d("95"),
            target: d("110"),
            thesis: "fixture".to_owned(),
        }
    }

    fn snapshot() -> MarketSnapshot {
        MarketSnapshot {
            snapshot_id: "snapshot-1".to_owned(),
            instrument: candidate().instrument,
            observed_at_ms: 2_000,
            received_at_ms: 2_100,
            bid: Some(d("99.9")),
            ask: Some(d("100.1")),
            last: Some(d("100")),
            base_volume_24h: Some(d("1000")),
            quality: DataQuality::Valid,
        }
    }

    #[test]
    fn risk_sizing_is_exact_and_respects_trade_budget() {
        let ledger = PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let engine = RiskEngine::new(PaperConfig::default()).expect("engine");
        let result = engine.review(&candidate(), &snapshot(), &ledger, 2_100);
        assert!(result.is_approved(), "{:?}", result.rejections);
        let sizing = result.sizing.expect("sizing");
        assert!(
            sizing
                .open_risk_after
                .checked_cmp(sizing.risk_budget)
                .is_some_and(|value| value.is_le())
        );
        assert!(sizing.notional.is_positive());
    }

    #[test]
    fn stale_and_cross_snapshot_evidence_fail_closed() {
        let ledger = PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let engine = RiskEngine::new(PaperConfig::default()).expect("engine");
        let stale = engine.review(&candidate(), &snapshot(), &ledger, 30_000);
        assert!(stale.rejections.contains(&RiskRejection::SnapshotTooOld));
        let mut wrong = snapshot();
        wrong.snapshot_id = "other".to_owned();
        let mismatched = engine.review(&candidate(), &wrong, &ledger, 2_100);
        assert!(
            mismatched
                .rejections
                .contains(&RiskRejection::SnapshotMismatch)
        );
    }

    #[test]
    fn paused_and_killed_ledger_cannot_approve_entries() {
        let mut ledger = PaperLedger::new(d("10000"), 2_100).expect("ledger");
        ledger.pause("operator pause", 2_200).expect("pause");
        let engine = RiskEngine::new(PaperConfig::default()).expect("engine");
        assert!(
            engine
                .review(&candidate(), &snapshot(), &ledger, 2_300)
                .rejections
                .contains(&RiskRejection::TradingPaused)
        );
        ledger.kill("operator kill", 2_400).expect("kill");
        assert!(
            engine
                .review(&candidate(), &snapshot(), &ledger, 2_500)
                .rejections
                .contains(&RiskRejection::TradingKilled)
        );
    }
    #[test]
    fn wide_spread_is_a_specific_risk_rejection() {
        let ledger = PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let config = PaperConfig {
            max_spread_bps: 10,
            ..PaperConfig::default()
        };
        let engine = RiskEngine::new(config).expect("engine");
        let result = engine.review(&candidate(), &snapshot(), &ledger, 2_100);
        assert!(result.rejections.contains(&RiskRejection::SpreadTooWide));
        assert!(result.authorization.is_none());
    }

    #[test]
    fn floor_division_never_rounds_position_size_up() {
        let result = super::div_floor_to_scale(d("1"), d("3"), 6).expect("division");
        assert_eq!(result.to_string(), "0.333333");
        assert!(
            result
                .checked_mul_to_scale(d("3"), 6)
                .is_some_and(|value| value.checked_cmp(d("1")).is_some_and(|order| order.is_le()))
        );
    }

    /// Deterministic seeded generator for reproducible property checks.
    struct Lcg(u64);

    impl Lcg {
        fn next_u64(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            self.0 >> 11
        }

        fn below(&mut self, bound: u64) -> u64 {
            self.next_u64() % bound
        }
    }

    fn scale(value: u64, scale_digits: u32) -> Decimal {
        Decimal::new(i128::from(value), scale_digits).expect("fixture decimal")
    }

    fn scenario(seed: u64) -> (TradeCandidate, MarketSnapshot, PaperConfig, i64) {
        let mut rng = Lcg(seed);
        let base = i128::from(rng.below(90_000)) + 10_000; // 100.00 .. 1000.00
        let entry = Decimal::new(base, 2).expect("entry");
        let stop_gap = Decimal::new(i128::from(rng.below(500)) + 50, 2).expect("stop gap");
        let target_gap = Decimal::new(i128::from(rng.below(900)) + 50, 2).expect("target gap");
        let stop = entry.checked_sub(stop_gap).expect("stop");
        let target = entry.checked_add(target_gap).expect("target");
        let candidate = TradeCandidate {
            candidate_id: CandidateId::new("candidate-prop").expect("id"),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            strategy_id: StrategyId::new("prop").expect("strategy"),
            strategy_version: "1.0.0".to_owned(),
            snapshot_id: "snapshot-prop".to_owned(),
            created_at_ms: 1_000,
            expires_at_ms: 1_000 + i64::try_from(rng.below(60_000)).expect("ttl"),
            side: CandidateSide::Long,
            entry,
            stop,
            target,
            thesis: "property fixture".to_owned(),
        };
        // Half-spread from 0 to 400 bps; most scenarios stay inside limits.
        let half_spread_bps = rng.below(400);
        let mid = entry;
        let spread = mul(mid, scale(half_spread_bps, 0))
            .and_then(|value| value.checked_div_to_scale(scale(10_000, 0), 8))
            .expect("spread");
        let half = spread
            .checked_div_to_scale(scale(2, 0), 8)
            .expect("half spread");
        let bid = mid.checked_sub(half).expect("bid");
        let ask = mid.checked_add(half).expect("ask");
        let snapshot = MarketSnapshot {
            snapshot_id: "snapshot-prop".to_owned(),
            instrument: candidate.instrument.clone(),
            observed_at_ms: 2_000,
            received_at_ms: 2_000 + i64::try_from(rng.below(500)).expect("receive"),
            bid: Some(bid),
            ask: Some(ask),
            last: Some(mid),
            base_volume_24h: Some(scale(1_000, 0)),
            quality: DataQuality::Valid,
        };
        // Limits are generated inside the validated envelope: every limit is
        // positive and at most 100%, and trade risk never exceeds open risk.
        let trade_bps = u32::try_from(rng.below(475) + 25).expect("bps");
        let open_bps = (trade_bps + u32::try_from(rng.below(475) + 1).expect("bps")).min(10_000);
        let config = PaperConfig {
            risk_limits: RiskLimits {
                max_trade_risk_bps: trade_bps.min(open_bps),
                max_open_risk_bps: open_bps,
                daily_loss_limit_bps: u32::try_from(rng.below(9_900) + 100).expect("bps"),
                max_single_asset_notional_bps: u32::try_from(rng.below(9_500) + 500).expect("bps"),
                max_positions: u16::try_from(rng.below(8) + 1).expect("positions"),
            },
            execution: ExecutionAssumptions {
                fee_bps: 40,
                half_spread_bps: 10,
                slippage_bps: 10,
                tick_size: scale(1, 2),
            },
            minimum_notional: scale(1, 0),
            max_snapshot_age_ms: i64::try_from(rng.below(20_000)).expect("age"),
            max_spread_bps: u16::try_from(rng.below(500) + 50).expect("spread bps"),
        };
        let now_ms = 2_000 + i64::try_from(rng.below(10_000)).expect("now");
        (candidate, snapshot, config, now_ms)
    }

    #[test]
    fn seeded_risk_properties_hold_across_generated_scenarios() {
        for seed in 1..=600_u64 {
            let (candidate, snapshot, config, now_ms) = scenario(seed * 2_654_435_761);
            let engine = RiskEngine::new(config).expect("engine");
            let ledger = PaperLedger::new(scale(10_000, 0), 2_000).expect("ledger");
            let assessment = engine.review(&candidate, &snapshot, &ledger, now_ms);

            // Approval is exactly the absence of typed rejections.
            assert_eq!(
                assessment.is_approved(),
                assessment.rejections.is_empty() && assessment.authorization.is_some(),
                "seed {seed}: {:?}",
                assessment.rejections
            );

            if let Some(sizing) = assessment.sizing.as_ref() {
                // An approved order never exceeds its budget or the cash on hand.
                assert!(
                    sizing
                        .open_risk_after
                        .checked_cmp(sizing.risk_budget)
                        .is_some_and(|order| order.is_le()),
                    "seed {seed}: risk budget exceeded"
                );
                assert!(
                    sizing.notional.is_positive()
                        && sizing
                            .notional
                            .checked_cmp(config.minimum_notional)
                            .is_some_and(|order| order.is_ge()),
                    "seed {seed}: below minimum notional"
                );
                assert!(
                    sizing
                        .notional
                        .checked_cmp(scale(10_000, 0))
                        .is_some_and(|order| order.is_le()),
                    "seed {seed}: notional above available cash"
                );
            }

            // Degrading an input can never manufacture an approval: review
            // reports every early-phase failure it hits and returns before
            // later checks, so the invariant is that approval never appears
            // from a worse input, not that the reason list only grows.
            let (older_candidate, older_snapshot, older_config, _) = scenario(seed * 2_654_435_761);
            let mut aged = older_snapshot.clone();
            aged.observed_at_ms = aged.observed_at_ms.saturating_sub(1_000_000);
            let aged_engine = RiskEngine::new(older_config).expect("engine");
            let aged_assessment = aged_engine.review(&older_candidate, &aged, &ledger, now_ms);
            if aged_assessment.authorization.is_some() {
                assert!(
                    assessment.authorization.is_some(),
                    "seed {seed}: a degraded snapshot produced an approval"
                );
            }
            assert!(
                aged_assessment.authorization.is_none() || aged_assessment.rejections.is_empty(),
                "seed {seed}: approval with live rejections"
            );

            // Snapshot identity mismatch always fails closed.
            let mut mismatched = snapshot.clone();
            mismatched.snapshot_id = "different-snapshot".to_owned();
            let mismatch = engine.review(&candidate, &mismatched, &ledger, now_ms);
            assert!(
                mismatch.authorization.is_none(),
                "seed {seed}: identity mismatch approved"
            );
        }
    }

    #[test]
    fn paused_and_killed_portfolios_never_approve() {
        let (candidate, snapshot, config, now_ms) = scenario(7);
        let engine = RiskEngine::new(config).expect("engine");
        let mut paused = PaperLedger::new(scale(10_000, 0), 2_000).expect("ledger");
        paused.pause("operator pause", 2_000).expect("pause");
        assert!(
            engine
                .review(&candidate, &snapshot, &paused, now_ms)
                .authorization
                .is_none()
        );
        let mut killed = PaperLedger::new(scale(10_000, 0), 2_000).expect("ledger");
        killed.kill("operator kill", 2_000).expect("kill");
        assert!(
            engine
                .review(&candidate, &snapshot, &killed, now_ms)
                .authorization
                .is_none()
        );
    }
}
