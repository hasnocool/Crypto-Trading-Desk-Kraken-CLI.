use crate::{CandidateId, Decimal, RiskDecision, TradeCandidate};

/// Initial operating modes. There is intentionally no live-trading variant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionMode {
    Research,
    Backtest,
    LocalPaper,
    KrakenPaper,
}

impl ExecutionMode {
    pub const fn permits_simulated_execution(self) -> bool {
        matches!(self, Self::LocalPaper | Self::KrakenPaper)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OrderSide {
    Buy,
    Sell,
}

/// Configured limits are in basis points (1 bp = 0.01%).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RiskLimits {
    pub max_trade_risk_bps: u32,
    pub max_open_risk_bps: u32,
    pub daily_loss_limit_bps: u32,
    pub max_single_asset_notional_bps: u32,
    pub max_positions: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiskLimitsError {
    ZeroLimit,
    LimitExceedsOneHundredPercent,
    TradeRiskExceedsOpenRisk,
    InvalidPositionCount,
}

impl RiskLimits {
    pub fn validate(self) -> Result<(), RiskLimitsError> {
        if self.max_trade_risk_bps == 0
            || self.max_open_risk_bps == 0
            || self.daily_loss_limit_bps == 0
            || self.max_single_asset_notional_bps == 0
        {
            return Err(RiskLimitsError::ZeroLimit);
        }
        if self.max_trade_risk_bps > 10_000
            || self.max_open_risk_bps > 10_000
            || self.daily_loss_limit_bps > 10_000
            || self.max_single_asset_notional_bps > 10_000
        {
            return Err(RiskLimitsError::LimitExceedsOneHundredPercent);
        }
        if self.max_trade_risk_bps > self.max_open_risk_bps {
            return Err(RiskLimitsError::TradeRiskExceedsOpenRisk);
        }
        if self.max_positions == 0 {
            return Err(RiskLimitsError::InvalidPositionCount);
        }
        Ok(())
    }
}

/// Paper-only order request. It requires a validated candidate and a matching,
/// approved deterministic risk decision. No executor exists in Milestone 0.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizedPaperOrder {
    candidate_id: CandidateId,
    instrument_symbol: String,
    side: OrderSide,
    quantity: Decimal,
    limit_price: Decimal,
    idempotency_key: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PaperOrderAuthorizationError {
    CandidateInvalid,
    RiskNotApproved,
    CandidateMismatch,
    InvalidQuantity,
    InvalidLimitPrice,
    InvalidIdempotencyKey,
}

impl AuthorizedPaperOrder {
    pub fn try_new(
        candidate: &TradeCandidate,
        decision: &RiskDecision,
        quantity: Decimal,
        limit_price: Decimal,
        idempotency_key: impl Into<String>,
    ) -> Result<Self, PaperOrderAuthorizationError> {
        candidate
            .validate()
            .map_err(|_| PaperOrderAuthorizationError::CandidateInvalid)?;

        if decision.kind != crate::RiskDecisionKind::Approved {
            return Err(PaperOrderAuthorizationError::RiskNotApproved);
        }
        if !decision.is_approved_for(&candidate.candidate_id) {
            return Err(PaperOrderAuthorizationError::CandidateMismatch);
        }
        if !quantity.is_positive() {
            return Err(PaperOrderAuthorizationError::InvalidQuantity);
        }
        if !limit_price.is_positive() {
            return Err(PaperOrderAuthorizationError::InvalidLimitPrice);
        }

        let idempotency_key = idempotency_key.into();
        if idempotency_key.trim().is_empty() || idempotency_key.len() > 128 {
            return Err(PaperOrderAuthorizationError::InvalidIdempotencyKey);
        }

        Ok(Self {
            candidate_id: candidate.candidate_id.clone(),
            instrument_symbol: candidate.instrument.symbol().to_owned(),
            side: OrderSide::Buy,
            quantity,
            limit_price,
            idempotency_key,
        })
    }

    pub fn candidate_id(&self) -> &CandidateId {
        &self.candidate_id
    }

    pub fn instrument_symbol(&self) -> &str {
        &self.instrument_symbol
    }

    pub const fn side(&self) -> OrderSide {
        self.side
    }

    pub const fn quantity(&self) -> Decimal {
        self.quantity
    }

    pub const fn limit_price(&self) -> Decimal {
        self.limit_price
    }

    pub fn idempotency_key(&self) -> &str {
        &self.idempotency_key
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{
        ExecutionMode, PaperOrderAuthorizationError, RiskDecision, RiskDecisionKind, RiskLimits,
        RiskLimitsError,
    };
    use crate::{
        CandidateId, CandidateSide, Decimal, InstrumentId, StrategyId, TradeCandidate, Venue,
    };

    fn candidate() -> TradeCandidate {
        TradeCandidate {
            candidate_id: CandidateId::new("candidate-1").expect("valid id"),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("valid instrument"),
            strategy_id: StrategyId::new("trend-v1").expect("valid strategy"),
            strategy_version: "1".to_owned(),
            snapshot_id: "snapshot-1".to_owned(),
            created_at_ms: 1,
            expires_at_ms: 10,
            side: CandidateSide::Long,
            entry: Decimal::new(100, 0).expect("valid decimal"),
            stop: Decimal::new(95, 0).expect("valid decimal"),
            target: Decimal::new(110, 0).expect("valid decimal"),
            thesis: "Test fixture".to_owned(),
        }
    }

    #[test]
    fn only_paper_modes_permit_simulated_execution() {
        assert!(!ExecutionMode::Research.permits_simulated_execution());
        assert!(!ExecutionMode::Backtest.permits_simulated_execution());
        assert!(ExecutionMode::LocalPaper.permits_simulated_execution());
        assert!(ExecutionMode::KrakenPaper.permits_simulated_execution());
    }

    #[test]
    fn risk_limits_reject_trade_risk_above_open_risk() {
        let limits = RiskLimits {
            max_trade_risk_bps: 150,
            max_open_risk_bps: 100,
            daily_loss_limit_bps: 150,
            max_single_asset_notional_bps: 2_000,
            max_positions: 3,
        };
        assert_eq!(
            limits.validate(),
            Err(RiskLimitsError::TradeRiskExceedsOpenRisk)
        );
    }

    #[test]
    fn paper_order_requires_matching_approval() {
        let candidate = candidate();
        let rejected = RiskDecision {
            candidate_id: candidate.candidate_id.clone(),
            kind: RiskDecisionKind::Rejected,
            reasons: vec!["risk limit".to_owned()],
        };
        let result = super::AuthorizedPaperOrder::try_new(
            &candidate,
            &rejected,
            Decimal::new(1, 3).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            "order-1",
        );
        assert_eq!(result, Err(PaperOrderAuthorizationError::RiskNotApproved));
    }

    #[test]
    fn paper_order_rejects_approval_for_another_candidate() {
        let candidate = candidate();
        let decision = RiskDecision {
            candidate_id: CandidateId::new("different-candidate").expect("valid id"),
            kind: RiskDecisionKind::Approved,
            reasons: Vec::new(),
        };
        let result = super::AuthorizedPaperOrder::try_new(
            &candidate,
            &decision,
            Decimal::new(1, 3).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            "order-1",
        );
        assert_eq!(result, Err(PaperOrderAuthorizationError::CandidateMismatch));
    }
}
