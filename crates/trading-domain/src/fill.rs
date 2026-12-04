use crate::{AuthorizedPaperOrder, Decimal, OrderSide};

/// Executed simulated fill. Fills are recorded facts: the deterministic
/// executor produces them, and they are never created by an AI agent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperFill {
    fill_id: String,
    idempotency_key: String,
    instrument_symbol: String,
    side: OrderSide,
    quantity: Decimal,
    price: Decimal,
    fee: Decimal,
    filled_at_ms: i64,
}

/// Fill identifier. Distinct from the order idempotency key so partial fills
/// of the same order remain individually addressable.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct FillId(String);

impl FillId {
    pub fn new(value: impl Into<String>) -> Result<Self, FillError> {
        let value = value.into();
        if value.trim().is_empty() || value.len() > 128 {
            return Err(FillError::InvalidFillId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Fail-closed reasons a proposed fill cannot be accepted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FillError {
    InvalidFillId,
    QuantityExceedsOrder,
    NonPositiveQuantity,
    NonPositivePrice,
    NegativeFee,
    InvalidTimestamp,
}

impl PaperFill {
    /// Builds a fill that is consistent with its authorized paper order.
    ///
    /// Fails closed when the filled quantity would exceed the authorized
    /// quantity, when prices or quantities are not positive, when the fee is
    /// negative, or when the fill timestamp is not representable.
    pub fn try_new(
        order: &AuthorizedPaperOrder,
        fill_id: impl Into<String>,
        quantity: Decimal,
        price: Decimal,
        fee: Decimal,
        filled_at_ms: i64,
    ) -> Result<Self, FillError> {
        let FillId(fill_id) = FillId::new(fill_id)?;

        if !quantity.is_positive() {
            return Err(FillError::NonPositiveQuantity);
        }
        if !price.is_positive() {
            return Err(FillError::NonPositivePrice);
        }
        if !fee.is_non_negative() {
            return Err(FillError::NegativeFee);
        }
        if filled_at_ms < 0 {
            return Err(FillError::InvalidTimestamp);
        }

        let authorized = order
            .quantity()
            .checked_sub(quantity)
            .and_then(|remaining| remaining.checked_cmp(Decimal::zero()))
            .ok_or(FillError::QuantityExceedsOrder)?;
        if authorized.is_lt() {
            return Err(FillError::QuantityExceedsOrder);
        }

        Ok(Self {
            fill_id,
            idempotency_key: order.idempotency_key().to_owned(),
            instrument_symbol: order.instrument_symbol().to_owned(),
            side: OrderSide::Buy,
            quantity,
            price,
            fee,
            filled_at_ms,
        })
    }

    pub fn fill_id(&self) -> &str {
        &self.fill_id
    }

    pub fn idempotency_key(&self) -> &str {
        &self.idempotency_key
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

    pub const fn price(&self) -> Decimal {
        self.price
    }

    pub const fn fee(&self) -> Decimal {
        self.fee
    }

    pub const fn filled_at_ms(&self) -> i64 {
        self.filled_at_ms
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{FillError, PaperFill};
    use crate::{
        AuthorizedPaperOrder, CandidateId, CandidateSide, Decimal, InstrumentId, OrderSide,
        RiskDecision, RiskDecisionKind, StrategyId, TradeCandidate, Venue,
    };

    fn order() -> AuthorizedPaperOrder {
        let candidate = TradeCandidate {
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
        };
        let decision = RiskDecision {
            candidate_id: candidate.candidate_id.clone(),
            kind: RiskDecisionKind::Approved,
            reasons: Vec::new(),
        };
        AuthorizedPaperOrder::try_new(
            &candidate,
            &decision,
            Decimal::new(5, 1).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            "order-1",
        )
        .expect("authorized order")
    }

    #[test]
    fn records_a_fill_consistent_with_its_order() {
        let fill = PaperFill::try_new(
            &order(),
            "fill-1",
            Decimal::new(2, 1).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            Decimal::new(1, 2).expect("valid decimal"),
            42,
        )
        .expect("valid fill");

        assert_eq!(fill.fill_id(), "fill-1");
        assert_eq!(fill.idempotency_key(), "order-1");
        assert_eq!(fill.instrument_symbol(), "BTC/USD");
        assert_eq!(fill.side(), OrderSide::Buy);
        assert_eq!(fill.filled_at_ms(), 42);
    }

    #[test]
    fn rejects_fill_quantity_above_the_authorized_quantity() {
        let result = PaperFill::try_new(
            &order(),
            "fill-2",
            Decimal::new(1, 0).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            Decimal::zero(),
            42,
        );
        assert_eq!(result.err(), Some(FillError::QuantityExceedsOrder));
    }

    #[test]
    fn rejects_negative_fee() {
        let result = PaperFill::try_new(
            &order(),
            "fill-3",
            Decimal::new(1, 1).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            Decimal::new(-1, 2).expect("valid decimal"),
            42,
        );
        assert_eq!(result.err(), Some(FillError::NegativeFee));
    }

    #[test]
    fn rejects_empty_fill_identifier() {
        let result = PaperFill::try_new(
            &order(),
            "   ",
            Decimal::new(1, 1).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            Decimal::zero(),
            42,
        );
        assert_eq!(result.err(), Some(FillError::InvalidFillId));
    }

    #[test]
    fn rejects_negative_fill_timestamp() {
        let result = PaperFill::try_new(
            &order(),
            "fill-4",
            Decimal::new(1, 1).expect("valid decimal"),
            Decimal::new(100, 0).expect("valid decimal"),
            Decimal::zero(),
            -1,
        );
        assert_eq!(result.err(), Some(FillError::InvalidTimestamp));
    }
}
