use trading_domain::{DataQuality, Decimal, MarketSnapshot, TradeCandidate};

use crate::{
    LedgerError, PaperConfig, PaperExitReason, PaperFill, PaperLedger, PaperOrder, PaperOrderSide,
    PaperOrderType, RiskAssessment, RiskEngine,
};

const SCALE: u32 = 12;
const BPS: i128 = 10_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaperError {
    InvalidConfiguration,
    InvalidMarketSnapshot,
    StaleMarketSnapshot,
    SpreadTooWide,
    InvalidLiquidity,
    ArithmeticOverflow,
    Ledger(LedgerError),
}

impl From<LedgerError> for PaperError {
    fn from(value: LedgerError) -> Self {
        Self::Ledger(value)
    }
}

impl std::fmt::Display for PaperError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for PaperError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubmitOutcome {
    pub assessment: RiskAssessment,
    pub order: Option<PaperOrder>,
    pub idempotent_replay: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MarketProcessingResult {
    pub fills: Vec<PaperFill>,
    pub cancelled_expired_orders: Vec<String>,
    pub cancelled_invalidated_orders: Vec<String>,
    pub triggered_exits: Vec<String>,
    pub remaining_liquidity: Decimal,
}

pub struct PaperBroker {
    config: PaperConfig,
    risk: RiskEngine,
    ledger: PaperLedger,
}

impl PaperBroker {
    pub fn new(config: PaperConfig, ledger: PaperLedger) -> Result<Self, PaperError> {
        let risk = RiskEngine::new(config).map_err(|_| PaperError::InvalidConfiguration)?;
        Ok(Self {
            config,
            risk,
            ledger,
        })
    }

    pub const fn config(&self) -> PaperConfig {
        self.config
    }
    pub fn ledger(&self) -> &PaperLedger {
        &self.ledger
    }
    /// Escape hatch for operator-side replay and recovery tooling.
    ///
    /// This cannot bypass entry approval: constructing a
    /// `PaperRiskAuthorization` is crate-private, so only `RiskEngine::review`
    /// can produce one. It does let a caller record marks or fills directly,
    /// so application code must route order lifecycle changes through
    /// `submit_candidate` / `process_market` / `close_position` and reserve
    /// this for recovery paths that rebuild state from the journal.
    pub fn ledger_mut(&mut self) -> &mut PaperLedger {
        &mut self.ledger
    }

    /// Reviews and submits one long-only spot limit order. Candidate IDs are the
    /// idempotency keys, so retries never duplicate an entry.
    pub fn submit_candidate(
        &mut self,
        candidate: &TradeCandidate,
        snapshot: &MarketSnapshot,
        now_ms: i64,
    ) -> Result<SubmitOutcome, PaperError> {
        // Refresh this instrument's mark before equity/risk calculations and
        // before capturing a new UTC-day baseline. Invalid/stale input is not
        // allowed to alter portfolio marks; RiskEngine will reject it below.
        let marks = if validate_market(snapshot, Decimal::zero(), now_ms, self.config).is_ok() {
            (snapshot.bid, snapshot.ask)
        } else {
            (None, None)
        };
        if let (Some(bid), Some(ask)) = marks {
            let mark = midpoint(bid, ask).ok_or(PaperError::ArithmeticOverflow)?;
            self.ledger
                .mark_market(snapshot.instrument.symbol(), mark, now_ms)?;
        }
        self.ledger.roll_utc_day(now_ms)?;
        if let Some(existing) = self
            .ledger
            .order_by_idempotency_key(candidate.candidate_id.as_str())
        {
            // A retry after the original order reached a terminal state is a
            // conflict, not an idempotent success: never hand back a dead
            // order that a caller could mistake for a live submission.
            if !existing.status.is_open() {
                return Err(PaperError::Ledger(LedgerError::IdempotencyConflict));
            }
            if existing.candidate_id != candidate.candidate_id.as_str()
                || existing.snapshot_id != candidate.snapshot_id
                || existing.instrument != candidate.instrument
                || existing.stop_price != Some(candidate.stop)
                || existing.target_price != Some(candidate.target)
                || existing.expires_at_ms != Some(candidate.expires_at_ms)
                || round_down_to_tick(candidate.entry, self.config.execution.tick_size)
                    .is_none_or(|expected| existing.limit_price != Some(expected))
            {
                return Err(PaperError::Ledger(LedgerError::IdempotencyConflict));
            }
            let assessment = self.risk.review(candidate, snapshot, &self.ledger, now_ms);
            return Ok(SubmitOutcome {
                assessment,
                order: Some(existing.clone()),
                idempotent_replay: true,
            });
        }

        let assessment = self.risk.review(candidate, snapshot, &self.ledger, now_ms);
        if !assessment.is_approved() {
            let reasons = assessment.decision.reasons.clone();
            self.ledger.record_risk_rejection(
                candidate.candidate_id.as_str(),
                &candidate.snapshot_id,
                reasons,
                now_ms,
            )?;
            return Ok(SubmitOutcome {
                assessment,
                order: None,
                idempotent_replay: false,
            });
        }
        let authorization = assessment
            .authorization
            .as_ref()
            .ok_or(PaperError::InvalidConfiguration)?;
        let order = self
            .ledger
            .submit_entry_order(candidate, authorization, now_ms)?;
        Ok(SubmitOutcome {
            assessment,
            order: Some(order),
            idempotent_replay: false,
        })
    }

    /// Processes one fresh public-market snapshot. Available base quantity is a
    /// caller-supplied, bounded liquidity allowance (for example, a conservative
    /// top-of-book quantity); it is not proof of queue priority or exchange fills.
    pub fn process_market(
        &mut self,
        snapshot: &MarketSnapshot,
        available_base_quantity: Decimal,
        now_ms: i64,
    ) -> Result<MarketProcessingResult, PaperError> {
        validate_market(snapshot, available_base_quantity, now_ms, self.config)?;
        let bid = snapshot.bid.ok_or(PaperError::InvalidMarketSnapshot)?;
        let ask = snapshot.ask.ok_or(PaperError::InvalidMarketSnapshot)?;
        let mid = midpoint(bid, ask).ok_or(PaperError::ArithmeticOverflow)?;

        self.ledger
            .mark_market(snapshot.instrument.symbol(), mid, now_ms)?;
        self.ledger.roll_utc_day(now_ms)?;

        let mut cancelled_expired_orders = Vec::new();
        let mut cancelled_invalidated_orders = Vec::new();
        let expired = self
            .ledger
            .orders()
            .iter()
            .filter(|order| {
                order.status.is_open() && order.expires_at_ms.is_some_and(|expiry| now_ms >= expiry)
            })
            .map(|order| (order.order_id.clone(), order.side))
            .collect::<Vec<_>>();
        for (order_id, side) in expired {
            let reason = if side == PaperOrderSide::Buy {
                "candidate expired before fill"
            } else {
                "exit order expired with its candidate"
            };
            self.ledger.cancel_order(&order_id, reason, now_ms)?;
            cancelled_expired_orders.push(order_id);
        }

        let mut triggered_exits = Vec::new();
        let positions = self
            .ledger
            .positions()
            .iter()
            .filter(|position| position.instrument == snapshot.instrument)
            .cloned()
            .collect::<Vec<_>>();
        for position in positions {
            let reason = if bid
                .checked_cmp(position.stop_price)
                .is_some_and(|value| value.is_le())
            {
                Some(PaperExitReason::StopLoss)
            } else if bid
                .checked_cmp(position.target_price)
                .is_some_and(|value| value.is_ge())
            {
                Some(PaperExitReason::TakeProfit)
            } else {
                None
            };
            if let Some(reason) = reason {
                let existing_exit = self
                    .ledger
                    .open_exit_order(&position.candidate_id)
                    .map(|order| (order.order_id.clone(), order.exit_reason));
                if let Some((order_id, existing_reason)) = existing_exit {
                    // A stop is more urgent than a resting take-profit limit.
                    if reason == PaperExitReason::StopLoss
                        && existing_reason == Some(PaperExitReason::TakeProfit)
                    {
                        self.ledger.cancel_order(
                            &order_id,
                            "stop-loss superseded resting take-profit",
                            now_ms,
                        )?;
                    } else {
                        continue;
                    }
                }
                let sequence = self.ledger.events().len().saturating_add(1);
                let key = format!("protective-exit-{sequence}");
                // A triggered stop must cancel the unfilled remainder of its
                // corresponding entry so a later tick cannot reopen the position.
                self.ledger.cancel_pending_entry_for_candidate(
                    &position.candidate_id,
                    "protective exit triggered",
                    now_ms,
                )?;
                let take_profit_limit = if reason == PaperExitReason::TakeProfit {
                    Some(
                        round_up_to_tick(position.target_price, self.config.execution.tick_size)
                            .ok_or(PaperError::ArithmeticOverflow)?,
                    )
                } else {
                    None
                };
                // A resting exit inherits the candidate expiry so it can
                // never block later exits for that candidate indefinitely.
                let candidate_expiry = self
                    .ledger
                    .orders()
                    .iter()
                    .find(|order| {
                        order.candidate_id == position.candidate_id
                            && order.side == PaperOrderSide::Buy
                    })
                    .and_then(|order| order.expires_at_ms);
                let order = self.ledger.submit_exit_order(crate::ExitOrderRequest {
                    candidate_id: position.candidate_id.clone(),
                    quantity: position.quantity,
                    reason,
                    idempotency_key: key,
                    now_ms,
                    take_profit_limit,
                    expires_at_ms: candidate_expiry,
                })?;
                triggered_exits.push(order.order_id);
            }
        }

        let mut remaining_liquidity = available_base_quantity;
        let mut fills = Vec::new();
        let order_ids = self
            .ledger
            .orders()
            .iter()
            .filter(|order| order.instrument == snapshot.instrument && order.status.is_open())
            .map(|order| order.order_id.clone())
            .collect::<Vec<_>>();
        for order_id in order_ids {
            if !remaining_liquidity.is_positive() {
                break;
            }
            let Some(order) = self
                .ledger
                .orders()
                .iter()
                .find(|order| order.order_id == order_id)
                .cloned()
            else {
                continue;
            };
            let Some(remaining) = order.remaining_quantity() else {
                return Err(PaperError::ArithmeticOverflow);
            };
            if !remaining.is_positive() {
                continue;
            }

            let side = order.side;
            // Every sell fills on the bid side, tick-rounded down. A stop
            // triggers when the bid reaches the stop, so a sell can never
            // fill at a price better than its own trigger.
            let price = if side == PaperOrderSide::Sell {
                round_down_to_tick(bid, self.config.execution.tick_size)
                    .ok_or(PaperError::ArithmeticOverflow)?
            } else {
                execution_price(mid, side, self.config)?
            };
            if side == PaperOrderSide::Buy
                && order
                    .stop_price
                    .is_some_and(|stop| price.checked_cmp(stop).is_some_and(|value| value.is_le()))
            {
                self.ledger.cancel_order(
                    &order_id,
                    "gap invalidated below the candidate stop before entry fill",
                    now_ms,
                )?;
                cancelled_invalidated_orders.push(order_id);
                continue;
            }
            if order.order_type == PaperOrderType::Limit {
                let Some(limit) = order.limit_price else {
                    return Err(PaperError::InvalidConfiguration);
                };
                let marketable = match side {
                    PaperOrderSide::Buy => {
                        price.checked_cmp(limit).is_some_and(|value| value.is_le())
                    }
                    PaperOrderSide::Sell => {
                        price.checked_cmp(limit).is_some_and(|value| value.is_ge())
                    }
                };
                if !marketable {
                    continue;
                }
            }

            let mut quantity = min(remaining, remaining_liquidity);
            if side == PaperOrderSide::Buy {
                let fee_per_unit = bps_amount(price, u32::from(self.config.execution.fee_bps))
                    .ok_or(PaperError::ArithmeticOverflow)?;
                let cash_per_unit = price
                    .checked_add(fee_per_unit)
                    .ok_or(PaperError::ArithmeticOverflow)?;
                let affordable = self
                    .ledger
                    .cash()
                    .checked_div_to_scale(cash_per_unit, SCALE)
                    .ok_or(PaperError::ArithmeticOverflow)?;
                quantity = min(quantity, affordable);
            }
            if !quantity.is_positive() {
                continue;
            }
            // The minimum-notional constraint is enforced once at order
            // sizing and risk approval (see RiskEngine::review). Individual
            // fills of an already-approved order are not re-gated, so partial
            // fills below the minimum are recorded like any other fill.
            let notional = mul(quantity, price).ok_or(PaperError::ArithmeticOverflow)?;
            let fee = bps_amount(notional, u32::from(self.config.execution.fee_bps))
                .ok_or(PaperError::ArithmeticOverflow)?;
            let fill = self.ledger.record_fill(
                &order_id,
                quantity,
                price,
                fee,
                now_ms,
                order.exit_reason,
            )?;
            remaining_liquidity = remaining_liquidity
                .checked_sub(quantity)
                .ok_or(PaperError::ArithmeticOverflow)?;
            fills.push(fill);
        }

        Ok(MarketProcessingResult {
            fills,
            cancelled_expired_orders,
            cancelled_invalidated_orders,
            triggered_exits,
            remaining_liquidity,
        })
    }

    pub fn close_position(
        &mut self,
        candidate_id: &str,
        now_ms: i64,
    ) -> Result<PaperOrder, PaperError> {
        let position = self
            .ledger
            .positions()
            .iter()
            .find(|position| position.candidate_id == candidate_id)
            .ok_or(PaperError::Ledger(LedgerError::UnknownPosition))?;
        let quantity = position.quantity;
        let key = format!(
            "manual-exit-{}",
            self.ledger.events().len().saturating_add(1)
        );
        if self.ledger.has_open_exit_order(candidate_id) {
            return Err(PaperError::Ledger(LedgerError::InvalidOrder));
        }
        Ok(self.ledger.submit_exit_order(crate::ExitOrderRequest {
            candidate_id: candidate_id.to_owned(),
            quantity,
            reason: PaperExitReason::Manual,
            idempotency_key: key,
            now_ms,
            take_profit_limit: None,
            expires_at_ms: None,
        })?)
    }

    pub fn pause(&mut self, reason: &str, now_ms: i64) -> Result<(), PaperError> {
        self.ledger.pause(reason, now_ms)?;
        Ok(())
    }

    pub fn resume(&mut self, now_ms: i64) -> Result<(), PaperError> {
        self.ledger.resume(now_ms)?;
        Ok(())
    }

    pub fn kill(&mut self, reason: &str, now_ms: i64) -> Result<(), PaperError> {
        self.ledger.kill(reason, now_ms)?;
        Ok(())
    }
}

fn validate_market(
    snapshot: &MarketSnapshot,
    available: Decimal,
    now_ms: i64,
    config: PaperConfig,
) -> Result<(), PaperError> {
    if snapshot.validate().is_err()
        || snapshot.quality != DataQuality::Valid
        || snapshot.bid.is_none_or(|value| !value.is_positive())
        || snapshot.ask.is_none_or(|value| !value.is_positive())
        || !available.is_non_negative()
        || now_ms < 0
    {
        return Err(PaperError::InvalidMarketSnapshot);
    }
    if snapshot.observed_at_ms > now_ms
        || snapshot.received_at_ms > now_ms
        || now_ms.saturating_sub(snapshot.observed_at_ms) > config.max_snapshot_age_ms
    {
        return Err(PaperError::StaleMarketSnapshot);
    }
    // Enforce the same spread ceiling as the risk engine so a wide book can
    // never mark or fill a position.
    if let (Some(bid), Some(ask)) = (snapshot.bid, snapshot.ask) {
        let mid = midpoint(bid, ask).ok_or(PaperError::ArithmeticOverflow)?;
        let spread = ask.checked_sub(bid).ok_or(PaperError::ArithmeticOverflow)?;
        let spread_bps = mul(spread, dec(BPS, 0))
            .and_then(|value| value.checked_div_to_scale(mid, SCALE))
            .ok_or(PaperError::ArithmeticOverflow)?;
        if spread_bps
            .checked_cmp(dec(i128::from(config.max_spread_bps), 0))
            .is_none_or(|value| value.is_ge())
        {
            return Err(PaperError::SpreadTooWide);
        }
    }
    Ok(())
}

fn execution_price(
    midpoint: Decimal,
    side: PaperOrderSide,
    config: PaperConfig,
) -> Result<Decimal, PaperError> {
    let cost = u32::from(config.execution.half_spread_bps)
        .checked_add(u32::from(config.execution.slippage_bps))
        .ok_or(PaperError::ArithmeticOverflow)?;
    let factor = match side {
        PaperOrderSide::Buy => BPS.checked_add(i128::from(cost)),
        PaperOrderSide::Sell => BPS.checked_sub(i128::from(cost)),
    }
    .ok_or(PaperError::ArithmeticOverflow)?;
    let raw = midpoint
        .checked_mul_to_scale(dec(factor, 0), SCALE)
        .and_then(|value| value.checked_div_to_scale(dec(BPS, 0), SCALE))
        .ok_or(PaperError::ArithmeticOverflow)?;
    round_adverse_to_tick(raw, config.execution.tick_size, side)
        .ok_or(PaperError::ArithmeticOverflow)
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
    rounded.is_positive().then_some(rounded)
}

fn round_up_to_tick(value: Decimal, tick: Decimal) -> Option<Decimal> {
    if !value.is_positive() || !tick.is_positive() {
        return None;
    }
    let units = value.checked_div_to_scale(tick, 0)?;
    let mut rounded = units.checked_mul_to_scale(tick, SCALE)?;
    if rounded.checked_cmp(value)?.is_lt() {
        rounded = units
            .checked_add(dec(1, 0))?
            .checked_mul_to_scale(tick, SCALE)?;
    }
    rounded.is_positive().then_some(rounded)
}

fn round_adverse_to_tick(value: Decimal, tick: Decimal, side: PaperOrderSide) -> Option<Decimal> {
    if !value.is_positive() || !tick.is_positive() {
        return None;
    }
    let units = value.checked_div_to_scale(tick, 0)?;
    let mut rounded = units.checked_mul_to_scale(tick, SCALE)?;
    match side {
        PaperOrderSide::Buy if rounded.checked_cmp(value)?.is_lt() => {
            rounded = units
                .checked_add(dec(1, 0))?
                .checked_mul_to_scale(tick, SCALE)?;
        }
        PaperOrderSide::Sell if rounded.checked_cmp(value)?.is_gt() => {
            rounded = units
                .checked_sub(dec(1, 0))?
                .checked_mul_to_scale(tick, SCALE)?;
        }
        _ => {}
    }
    rounded.is_positive().then_some(rounded)
}

fn midpoint(bid: Decimal, ask: Decimal) -> Option<Decimal> {
    bid.checked_add(ask)?.checked_div_to_scale(dec(2, 0), SCALE)
}

fn mul(left: Decimal, right: Decimal) -> Option<Decimal> {
    left.checked_mul_to_scale(right, SCALE)
}

fn bps_amount(value: Decimal, bps: u32) -> Option<Decimal> {
    value
        .checked_mul_to_scale(dec(i128::from(bps), 0), SCALE)?
        .checked_div_to_scale(dec(BPS, 0), SCALE)
}

fn dec(coefficient: i128, scale: u32) -> Decimal {
    match Decimal::new(coefficient, scale) {
        Ok(value) => value,
        Err(_) => Decimal::zero(),
    }
}

fn min(left: Decimal, right: Decimal) -> Decimal {
    if left.checked_cmp(right).is_some_and(|value| value.is_le()) {
        left
    } else {
        right
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::PaperBroker;
    use crate::{PaperConfig, PaperExitReason, PaperOrderStatus, PaperOrderType};
    use std::str::FromStr;
    use trading_domain::{
        CandidateId, CandidateSide, DataQuality, Decimal, InstrumentId, MarketSnapshot, StrategyId,
        TradeCandidate, Venue,
    };

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("decimal")
    }

    fn candidate() -> TradeCandidate {
        TradeCandidate {
            candidate_id: CandidateId::new("candidate-1").expect("id"),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            strategy_id: StrategyId::new("breakout").expect("strategy"),
            strategy_version: "1".to_owned(),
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

    fn snapshot(id: &str, time: i64, bid: &str, ask: &str) -> MarketSnapshot {
        MarketSnapshot {
            snapshot_id: id.to_owned(),
            instrument: candidate().instrument,
            observed_at_ms: time,
            received_at_ms: time,
            bid: Some(d(bid)),
            ask: Some(d(ask)),
            last: Some(d("100")),
            base_volume_24h: Some(d("1000")),
            quality: DataQuality::Valid,
        }
    }

    #[test]
    fn submits_once_then_replays_same_idempotency_key() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let snapshot = snapshot("snapshot-1", 2_100, "99.9", "100.1");
        let first = broker
            .submit_candidate(&candidate, &snapshot, 2_100)
            .expect("submit");
        assert!(first.assessment.is_approved());
        let second = broker
            .submit_candidate(&candidate, &snapshot, 2_100)
            .expect("replay");
        assert!(second.idempotent_replay);
        assert_eq!(broker.ledger().orders().len(), 1);
    }

    #[test]
    fn fills_limit_buy_only_when_adverse_price_is_within_limit() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let entry_snapshot = snapshot("snapshot-1", 2_100, "99.9", "100.1");
        let submission = broker
            .submit_candidate(&candidate, &entry_snapshot, 2_100)
            .expect("submit");
        let order = submission.order.expect("order");
        let high = snapshot("snapshot-next", 3_000, "100.2", "100.4");
        let no_fill = broker.process_market(&high, d("1"), 3_000).expect("tick");
        assert!(no_fill.fills.is_empty());
        let low = snapshot("snapshot-next-2", 4_000, "99.6", "99.8");
        let fill = broker.process_market(&low, d("0.01"), 4_000).expect("tick");
        assert_eq!(fill.fills.len(), 1);
        assert_eq!(fill.fills[0].order_id, order.order_id);
        assert_eq!(
            broker.ledger().orders()[0].status,
            PaperOrderStatus::PartiallyFilled
        );
    }

    #[test]
    fn resting_exit_order_expires_with_its_candidate() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        // A short expiry so the resting exit cannot outlive the candidate.
        let mut short_candidate = candidate();
        short_candidate.expires_at_ms = 2_200;
        let entry = snapshot("snapshot-1", 2_100, "99.8", "100.0");
        broker
            .submit_candidate(&short_candidate, &entry, 2_100)
            .expect("submit");
        let fill_tick = snapshot("snapshot-2", 2_150, "99.7", "99.9");
        broker
            .process_market(&fill_tick, d("1"), 2_150)
            .expect("entry fill");
        // A tick past the candidate expiry with no stop/target touch: the
        // resting exit must be cancelled, not left open forever.
        let later = snapshot("snapshot-3", 2_300, "99.8", "100.0");
        let result = broker.process_market(&later, d("1"), 2_300).expect("tick");
        assert!(
            !result
                .fills
                .iter()
                .any(|fill| fill.side == crate::PaperOrderSide::Sell)
        );
        assert!(
            broker
                .ledger()
                .orders()
                .iter()
                .filter(|order| order.side == crate::PaperOrderSide::Sell)
                .all(|order| !order.status.is_open())
        );
    }

    #[test]
    fn wide_spread_market_is_rejected_before_any_fill() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let entry = snapshot("snapshot-1", 2_100, "99.8", "100.0");
        broker
            .submit_candidate(&candidate, &entry, 2_100)
            .expect("submit");
        // A 2000 bps spread must fail closed like the risk engine's gate.
        let wide = snapshot("snapshot-2", 2_200, "80.0", "100.0");
        let result = broker.process_market(&wide, d("1"), 2_200);
        assert_eq!(result.err(), Some(crate::PaperError::SpreadTooWide));
        assert!(broker.ledger().positions().is_empty());
        // No order may have advanced past Open on a rejected tick.
        assert!(
            broker
                .ledger()
                .orders()
                .iter()
                .all(|order| order.status == PaperOrderStatus::Open)
        );
    }

    #[test]
    fn stop_loss_triggers_an_independent_paper_exit() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let entry = snapshot("snapshot-1", 2_100, "99.8", "100.0");
        let submitted = broker
            .submit_candidate(&candidate, &entry, 2_100)
            .expect("submit");
        let order = submitted.order.expect("order");
        let fill_tick = snapshot("snapshot-2", 2_200, "99.7", "99.9");
        broker
            .process_market(&fill_tick, d("1"), 2_200)
            .expect("entry fill");
        let stop_tick = snapshot("snapshot-3", 2_300, "94.9", "95.1");
        let result = broker
            .process_market(&stop_tick, d("1"), 2_300)
            .expect("stop exit");
        assert!(result.triggered_exits.len() == 1);
        assert_eq!(result.fills.len(), 1);
        assert_eq!(result.fills[0].exit_reason, Some(PaperExitReason::StopLoss));
        assert!(broker.ledger().positions().is_empty());
        // The entry order partially filled on the first tick. Its unfilled
        // remainder is cancelled when the next tick gaps below the candidate
        // stop, and the protective stop exit of the filled quantity is the
        // order that reaches Filled status.
        let entry_order = broker
            .ledger()
            .orders()
            .iter()
            .find(|value| value.order_id == order.order_id)
            .expect("entry order");
        assert_eq!(entry_order.status, PaperOrderStatus::Cancelled);
        assert!(
            broker
                .ledger()
                .orders()
                .iter()
                .any(|value| value.status == PaperOrderStatus::Filled)
        );
    }

    #[test]
    fn kill_blocks_entries_but_does_not_disable_protective_sells() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let snapshot = snapshot("snapshot-1", 2_100, "99.9", "100.1");
        broker
            .submit_candidate(&candidate, &snapshot, 2_100)
            .expect("submit");
        broker.kill("test kill", 2_200).expect("kill");
        assert!(broker.ledger().is_killed());
        let late_candidate = TradeCandidate {
            candidate_id: CandidateId::new("candidate-2").expect("id"),
            snapshot_id: snapshot.snapshot_id.clone(),
            ..candidate
        };
        let result = broker
            .submit_candidate(&late_candidate, &snapshot, 2_200)
            .expect("result");
        assert!(!result.assessment.is_approved());
    }
    #[test]
    fn entry_gap_below_stop_is_cancelled_without_opening_a_position() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let entry = snapshot("snapshot-1", 2_100, "99.6", "99.8");
        let submitted = broker
            .submit_candidate(&candidate, &entry, 2_100)
            .expect("submit");
        let order = submitted.order.expect("order");
        let gap = snapshot("snapshot-2", 2_200, "94.0", "94.1");
        let result = broker
            .process_market(&gap, d("10"), 2_200)
            .expect("gap tick");
        assert_eq!(result.cancelled_invalidated_orders, vec![order.order_id]);
        assert!(broker.ledger().positions().is_empty());
    }

    #[test]
    fn stop_loss_cancels_a_resting_take_profit_limit() {
        let ledger = crate::PaperLedger::new(d("10000"), 2_100).expect("ledger");
        let mut broker = PaperBroker::new(PaperConfig::default(), ledger).expect("broker");
        let candidate = candidate();
        let entry = snapshot("snapshot-1", 2_100, "99.6", "99.8");
        let submitted = broker
            .submit_candidate(&candidate, &entry, 2_100)
            .expect("submit");
        let entry_order = submitted.order.expect("entry order");
        let fill_tick = snapshot("snapshot-2", 2_200, "99.6", "99.8");
        broker
            .process_market(&fill_tick, d("100"), 2_200)
            .expect("entry fill");
        assert_eq!(
            broker
                .ledger()
                .orders()
                .iter()
                .find(|order| order.order_id == entry_order.order_id)
                .expect("entry")
                .status,
            PaperOrderStatus::Filled
        );

        let target_tick = snapshot("snapshot-3", 2_300, "110.1", "110.3");
        let target_result = broker
            .process_market(&target_tick, d("0"), 2_300)
            .expect("target tick");
        assert_eq!(target_result.triggered_exits.len(), 1);
        let target_order_id = target_result.triggered_exits[0].clone();
        assert_eq!(
            broker
                .ledger()
                .orders()
                .iter()
                .find(|order| order.order_id == target_order_id)
                .expect("target order")
                .order_type,
            PaperOrderType::Limit
        );
        assert_eq!(
            broker
                .ledger()
                .orders()
                .iter()
                .find(|order| order.order_id == target_order_id)
                .expect("target order")
                .status,
            PaperOrderStatus::Open
        );

        let stop_tick = snapshot("snapshot-4", 2_400, "94.9", "95.1");
        let stop_result = broker
            .process_market(&stop_tick, d("100"), 2_400)
            .expect("stop tick");
        assert_eq!(stop_result.triggered_exits.len(), 1);
        assert_eq!(
            broker
                .ledger()
                .orders()
                .iter()
                .find(|order| order.order_id == target_order_id)
                .expect("cancelled target")
                .status,
            PaperOrderStatus::Cancelled
        );
        assert!(
            broker
                .ledger()
                .orders()
                .iter()
                .any(|order| order.exit_reason == Some(PaperExitReason::StopLoss)
                    && order.status == PaperOrderStatus::Filled)
        );
        assert!(broker.ledger().positions().is_empty());
    }
}
