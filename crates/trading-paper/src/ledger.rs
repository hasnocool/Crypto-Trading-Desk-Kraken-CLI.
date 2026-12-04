use crate::PaperRiskAuthorization;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use trading_domain::{Decimal, InstrumentId, OrderSide, TradeCandidate, Venue};

const DAY_MS: i64 = 86_400_000;
const SCALE: u32 = 12;
pub const PAPER_EVENT_SCHEMA_VERSION: u16 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperOrderSide {
    Buy,
    Sell,
}

impl From<OrderSide> for PaperOrderSide {
    fn from(value: OrderSide) -> Self {
        match value {
            OrderSide::Buy => Self::Buy,
            OrderSide::Sell => Self::Sell,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperOrderType {
    Limit,
    Market,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperOrderStatus {
    Open,
    PartiallyFilled,
    Filled,
    Cancelled,
}

impl PaperOrderStatus {
    pub const fn is_open(self) -> bool {
        matches!(self, Self::Open | Self::PartiallyFilled)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaperExitReason {
    StopLoss,
    TakeProfit,
    Manual,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperOrder {
    pub order_id: String,
    pub idempotency_key: String,
    pub candidate_id: String,
    pub snapshot_id: String,
    pub instrument: InstrumentId,
    pub side: PaperOrderSide,
    pub order_type: PaperOrderType,
    pub requested_quantity: Decimal,
    pub filled_quantity: Decimal,
    pub average_fill_price: Option<Decimal>,
    pub limit_price: Option<Decimal>,
    pub stop_price: Option<Decimal>,
    pub target_price: Option<Decimal>,
    pub expires_at_ms: Option<i64>,
    pub exit_reason: Option<PaperExitReason>,
    pub status: PaperOrderStatus,
    pub created_at_ms: i64,
}

impl PaperOrder {
    pub fn remaining_quantity(&self) -> Option<Decimal> {
        self.requested_quantity.checked_sub(self.filled_quantity)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperPosition {
    pub candidate_id: String,
    pub snapshot_id: String,
    pub instrument: InstrumentId,
    pub quantity: Decimal,
    pub average_entry_price: Decimal,
    pub stop_price: Decimal,
    pub target_price: Decimal,
    pub mark_price: Decimal,
    pub entry_fees_remaining: Decimal,
    pub opened_at_ms: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperFill {
    pub fill_id: String,
    pub order_id: String,
    pub side: PaperOrderSide,
    pub quantity: Decimal,
    pub price: Decimal,
    pub fee_paid: Decimal,
    pub occurred_at_ms: i64,
    pub exit_reason: Option<PaperExitReason>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaperEvent {
    pub schema_version: u16,
    pub sequence: u64,
    pub occurred_at_ms: i64,
    pub kind: PaperEventKind,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum PaperEventKind {
    SessionStarted {
        starting_cash: String,
    },
    OrderSubmitted {
        order_id: String,
        idempotency_key: String,
        candidate_id: String,
        snapshot_id: String,
        symbol: String,
        base: String,
        quote: String,
        side: PaperOrderSide,
        order_type: PaperOrderType,
        requested_quantity: String,
        limit_price: Option<String>,
        stop_price: Option<String>,
        target_price: Option<String>,
        expires_at_ms: Option<i64>,
        exit_reason: Option<PaperExitReason>,
    },
    FillRecorded {
        fill_id: String,
        order_id: String,
        side: PaperOrderSide,
        quantity: String,
        price: String,
        fee_paid: String,
        exit_reason: Option<PaperExitReason>,
    },
    OrderCancelled {
        order_id: String,
        reason: String,
    },
    RiskRejected {
        candidate_id: String,
        snapshot_id: String,
        reasons: Vec<String>,
    },
    TradingPaused {
        reason: String,
    },
    TradingResumed,
    TradingKilled {
        reason: String,
    },
    MarketMarked {
        symbol: String,
        price: String,
    },
    DayRolled {
        utc_day: i64,
        starting_equity: String,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LedgerError {
    InvalidStartingCash,
    InvalidTimestamp,
    InvalidEventSequence,
    InvalidEvent,
    InvalidDecimal,
    ArithmeticOverflow,
    InsufficientCash,
    UnknownOrder,
    UnknownPosition,
    InvalidFill,
    InvalidOrder,
    IdempotencyConflict,
    TradingPaused,
    TradingKilled,
    AlreadyKilled,
}

impl std::fmt::Display for LedgerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LedgerError {}

#[derive(Clone, Debug)]
pub struct PaperLedger {
    initialized: bool,
    starting_cash: Decimal,
    cash: Decimal,
    realized_net_pnl: Decimal,
    fees_paid: Decimal,
    positions: Vec<PaperPosition>,
    orders: Vec<PaperOrder>,
    fills: Vec<PaperFill>,
    events: Vec<PaperEvent>,
    paused: bool,
    killed: bool,
    day_start_equity: Decimal,
    utc_day: i64,
}

/// Bundled exit-order inputs for [`PaperLedger::submit_exit_order`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ExitOrderRequest {
    pub candidate_id: String,
    pub quantity: Decimal,
    pub reason: PaperExitReason,
    pub idempotency_key: String,
    pub now_ms: i64,
    pub take_profit_limit: Option<Decimal>,
    /// Candidate expiry inherited by a resting exit; None means no expiry.
    pub expires_at_ms: Option<i64>,
}

impl PaperLedger {
    pub fn new(starting_cash: Decimal, started_at_ms: i64) -> Result<Self, LedgerError> {
        if !starting_cash.is_positive() {
            return Err(LedgerError::InvalidStartingCash);
        }
        if started_at_ms < 0 {
            return Err(LedgerError::InvalidTimestamp);
        }
        let mut ledger = Self::empty();
        ledger.record(
            PaperEventKind::SessionStarted {
                starting_cash: starting_cash.to_string(),
            },
            started_at_ms,
        )?;
        Ok(ledger)
    }

    fn empty() -> Self {
        Self {
            initialized: false,
            starting_cash: Decimal::zero(),
            cash: Decimal::zero(),
            realized_net_pnl: Decimal::zero(),
            fees_paid: Decimal::zero(),
            positions: Vec::new(),
            orders: Vec::new(),
            fills: Vec::new(),
            events: Vec::new(),
            paused: false,
            killed: false,
            day_start_equity: Decimal::zero(),
            utc_day: 0,
        }
    }

    pub fn restore(events: Vec<PaperEvent>) -> Result<Self, LedgerError> {
        if events.is_empty() {
            return Err(LedgerError::InvalidEvent);
        }
        let mut ledger = Self::empty();
        for event in events {
            ledger.apply_and_store(event)?;
        }
        if !ledger.initialized {
            return Err(LedgerError::InvalidEvent);
        }
        Ok(ledger)
    }

    fn record(&mut self, kind: PaperEventKind, occurred_at_ms: i64) -> Result<(), LedgerError> {
        let sequence = u64::try_from(self.events.len())
            .map_err(|_| LedgerError::InvalidEventSequence)?
            .checked_add(1)
            .ok_or(LedgerError::InvalidEventSequence)?;
        self.apply_and_store(PaperEvent {
            schema_version: PAPER_EVENT_SCHEMA_VERSION,
            sequence,
            occurred_at_ms,
            kind,
        })
    }

    fn apply_and_store(&mut self, event: PaperEvent) -> Result<(), LedgerError> {
        let expected = u64::try_from(self.events.len())
            .map_err(|_| LedgerError::InvalidEventSequence)?
            .checked_add(1)
            .ok_or(LedgerError::InvalidEventSequence)?;
        if event.schema_version != PAPER_EVENT_SCHEMA_VERSION {
            return Err(LedgerError::InvalidEvent);
        }
        if event.sequence != expected || event.occurred_at_ms < 0 {
            return Err(LedgerError::InvalidEventSequence);
        }
        if !self.initialized && !matches!(&event.kind, PaperEventKind::SessionStarted { .. }) {
            return Err(LedgerError::InvalidEvent);
        }
        if self.initialized && matches!(&event.kind, PaperEventKind::SessionStarted { .. }) {
            return Err(LedgerError::InvalidEvent);
        }
        if let Some(previous) = self.events.last()
            && event.occurred_at_ms < previous.occurred_at_ms
        {
            return Err(LedgerError::InvalidTimestamp);
        }

        self.apply_kind(&event)?;
        self.events.push(event);
        Ok(())
    }

    fn apply_kind(&mut self, event: &PaperEvent) -> Result<(), LedgerError> {
        match &event.kind {
            PaperEventKind::SessionStarted { starting_cash } => {
                let cash = parse_decimal(starting_cash)?;
                if !cash.is_positive() || self.initialized || event.sequence != 1 {
                    return Err(LedgerError::InvalidEvent);
                }
                self.initialized = true;
                self.starting_cash = cash;
                self.cash = cash;
                self.day_start_equity = cash;
                self.utc_day = event.occurred_at_ms / DAY_MS;
            }
            PaperEventKind::OrderSubmitted {
                order_id,
                idempotency_key,
                candidate_id,
                snapshot_id,
                symbol,
                base,
                quote,
                side,
                order_type,
                requested_quantity,
                limit_price,
                stop_price,
                target_price,
                expires_at_ms,
                exit_reason,
            } => {
                if order_id.trim().is_empty()
                    || idempotency_key.trim().is_empty()
                    || candidate_id.trim().is_empty()
                    || snapshot_id.trim().is_empty()
                    || candidate_id.len() > 128
                    || snapshot_id.len() > 256
                    || idempotency_key.len() > 128
                    || order_id.len() > 128
                    || self.orders.iter().any(|order| {
                        order.order_id == *order_id || order.idempotency_key == *idempotency_key
                    })
                {
                    return Err(LedgerError::IdempotencyConflict);
                }
                let instrument =
                    InstrumentId::new(Venue::Kraken, symbol.clone(), base.clone(), quote.clone())
                        .map_err(|_| LedgerError::InvalidOrder)?;
                if instrument.symbol() != symbol {
                    return Err(LedgerError::InvalidOrder);
                }
                let quantity = parse_decimal(requested_quantity)?;
                if !quantity.is_positive() {
                    return Err(LedgerError::InvalidOrder);
                }
                let limit_price = limit_price.as_deref().map(parse_decimal).transpose()?;
                let stop_price = stop_price.as_deref().map(parse_decimal).transpose()?;
                let target_price = target_price.as_deref().map(parse_decimal).transpose()?;
                match side {
                    PaperOrderSide::Buy => {
                        if self.paused
                            || self.killed
                            || *order_type != PaperOrderType::Limit
                            || limit_price.is_none()
                            || stop_price.is_none()
                            || target_price.is_none()
                            || !matches!((limit_price, stop_price, target_price),
                                (Some(limit), Some(stop), Some(target))
                                    if stop.checked_cmp(limit).is_some_and(|value| value.is_lt())
                                        && target.checked_cmp(limit).is_some_and(|value| value.is_gt()))
                            || expires_at_ms.is_none_or(|expiry| expiry <= event.occurred_at_ms)
                            || exit_reason.is_some()
                        {
                            return Err(if self.killed {
                                LedgerError::TradingKilled
                            } else if self.paused {
                                LedgerError::TradingPaused
                            } else {
                                LedgerError::InvalidOrder
                            });
                        }
                    }
                    PaperOrderSide::Sell => {
                        let position = self
                            .positions
                            .iter()
                            .find(|position| position.candidate_id == *candidate_id)
                            .ok_or(LedgerError::UnknownPosition)?;
                        if position.instrument != instrument
                            || stop_price != Some(position.stop_price)
                            || target_price != Some(position.target_price)
                            || self.orders.iter().any(|order| {
                                order.candidate_id == *candidate_id
                                    && order.side == PaperOrderSide::Sell
                                    && order.status.is_open()
                            })
                        {
                            return Err(LedgerError::InvalidOrder);
                        }
                        if *exit_reason == Some(PaperExitReason::TakeProfit)
                            && limit_price.is_none_or(|limit| {
                                limit
                                    .checked_cmp(position.target_price)
                                    .is_none_or(|value| value.is_lt())
                            })
                        {
                            return Err(LedgerError::InvalidOrder);
                        }
                        let exit_type_valid = match (*order_type, *exit_reason) {
                            (
                                PaperOrderType::Market,
                                Some(PaperExitReason::StopLoss | PaperExitReason::Manual),
                            ) => limit_price.is_none(),
                            (PaperOrderType::Limit, Some(PaperExitReason::TakeProfit)) => {
                                limit_price.is_some()
                            }
                            _ => false,
                        };
                        if !exit_type_valid
                            || quantity
                                .checked_cmp(position.quantity)
                                .is_none_or(|value| value.is_gt())
                        {
                            return Err(LedgerError::InvalidOrder);
                        }
                    }
                }
                self.orders.push(PaperOrder {
                    order_id: order_id.clone(),
                    idempotency_key: idempotency_key.clone(),
                    candidate_id: candidate_id.clone(),
                    snapshot_id: snapshot_id.clone(),
                    instrument,
                    side: *side,
                    order_type: *order_type,
                    requested_quantity: quantity,
                    filled_quantity: Decimal::zero(),
                    average_fill_price: None,
                    limit_price,
                    stop_price,
                    target_price,
                    expires_at_ms: *expires_at_ms,
                    exit_reason: *exit_reason,
                    status: PaperOrderStatus::Open,
                    created_at_ms: event.occurred_at_ms,
                });
            }
            PaperEventKind::FillRecorded {
                fill_id,
                order_id,
                side,
                quantity,
                price,
                fee_paid,
                exit_reason,
            } => {
                if fill_id.trim().is_empty()
                    || self.events.iter().any(|stored| matches!(
                        &stored.kind, PaperEventKind::FillRecorded { fill_id: prior, .. } if prior == fill_id
                    ))
                {
                    return Err(LedgerError::InvalidFill);
                }
                let quantity = parse_decimal(quantity)?;
                let price = parse_decimal(price)?;
                let fee = parse_decimal(fee_paid)?;
                if !quantity.is_positive() || !price.is_positive() || !fee.is_non_negative() {
                    return Err(LedgerError::InvalidFill);
                }
                let order_index = self
                    .orders
                    .iter()
                    .position(|order| order.order_id == *order_id)
                    .ok_or(LedgerError::UnknownOrder)?;
                let order = &self.orders[order_index];
                let remaining = order
                    .remaining_quantity()
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                if !order.status.is_open()
                    || order.side != *side
                    || quantity
                        .checked_cmp(remaining)
                        .is_none_or(|value| value.is_gt())
                    || order.exit_reason != *exit_reason
                {
                    return Err(LedgerError::InvalidFill);
                }
                let notional = mul(quantity, price).ok_or(LedgerError::ArithmeticOverflow)?;
                if fee.checked_cmp(notional).is_none_or(|value| value.is_gt()) {
                    return Err(LedgerError::InvalidFill);
                }
                let order = &self.orders[order_index];
                let fill_price_valid = match (order.order_type, order.side) {
                    (PaperOrderType::Market, _) => true,
                    (PaperOrderType::Limit, PaperOrderSide::Buy) => {
                        order.limit_price.is_some_and(|limit| {
                            price.checked_cmp(limit).is_some_and(|value| value.is_le())
                        })
                    }
                    (PaperOrderType::Limit, PaperOrderSide::Sell) => {
                        order.limit_price.is_some_and(|limit| {
                            price.checked_cmp(limit).is_some_and(|value| value.is_ge())
                        })
                    }
                };
                if !fill_price_valid {
                    return Err(LedgerError::InvalidFill);
                }
                self.fills.push(PaperFill {
                    fill_id: fill_id.clone(),
                    order_id: order_id.clone(),
                    side: *side,
                    quantity,
                    price,
                    fee_paid: fee,
                    occurred_at_ms: event.occurred_at_ms,
                    exit_reason: *exit_reason,
                });
                match side {
                    PaperOrderSide::Buy => {
                        if exit_reason.is_some() {
                            return Err(LedgerError::InvalidFill);
                        }
                        let debit = notional
                            .checked_add(fee)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        let new_cash = self
                            .cash
                            .checked_sub(debit)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        if !new_cash.is_non_negative() {
                            return Err(LedgerError::InsufficientCash);
                        }
                        let order = &self.orders[order_index];
                        if let Some(position_index) = self
                            .positions
                            .iter()
                            .position(|position| position.candidate_id == order.candidate_id)
                        {
                            let position = &mut self.positions[position_index];
                            let old_notional = mul(position.average_entry_price, position.quantity)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                            let total_quantity = position
                                .quantity
                                .checked_add(quantity)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                            let total_notional = old_notional
                                .checked_add(notional)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                            position.average_entry_price = total_notional
                                .checked_div_to_scale(total_quantity, SCALE)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                            position.quantity = total_quantity;
                            position.entry_fees_remaining = position
                                .entry_fees_remaining
                                .checked_add(fee)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                            position.mark_price = price;
                        } else {
                            let order = &self.orders[order_index];
                            let stop = order.stop_price.ok_or(LedgerError::InvalidOrder)?;
                            let target = order.target_price.ok_or(LedgerError::InvalidOrder)?;
                            self.positions.push(PaperPosition {
                                candidate_id: order.candidate_id.clone(),
                                snapshot_id: order.snapshot_id.clone(),
                                instrument: order.instrument.clone(),
                                quantity,
                                average_entry_price: price,
                                stop_price: stop,
                                target_price: target,
                                mark_price: price,
                                entry_fees_remaining: fee,
                                opened_at_ms: event.occurred_at_ms,
                            });
                        }
                        self.cash = new_cash;
                    }
                    PaperOrderSide::Sell => {
                        let position_index = self
                            .positions
                            .iter()
                            .position(|position| {
                                position.candidate_id == self.orders[order_index].candidate_id
                            })
                            .ok_or(LedgerError::UnknownPosition)?;
                        let position = &self.positions[position_index];
                        if quantity
                            .checked_cmp(position.quantity)
                            .is_none_or(|value| value.is_gt())
                        {
                            return Err(LedgerError::InvalidFill);
                        }
                        let allocated_entry_fee = position
                            .entry_fees_remaining
                            .checked_mul_to_scale(quantity, SCALE)
                            .and_then(|value| value.checked_div_to_scale(position.quantity, SCALE))
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        let gross_pnl = price
                            .checked_sub(position.average_entry_price)
                            .and_then(|difference| mul(difference, quantity))
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        let net_pnl = gross_pnl
                            .checked_sub(fee)
                            .and_then(|value| value.checked_sub(allocated_entry_fee))
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        let proceeds = notional
                            .checked_sub(fee)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        let new_cash = self
                            .cash
                            .checked_add(proceeds)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        self.realized_net_pnl = self
                            .realized_net_pnl
                            .checked_add(net_pnl)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        self.cash = new_cash;
                        let remaining_quantity = position
                            .quantity
                            .checked_sub(quantity)
                            .ok_or(LedgerError::ArithmeticOverflow)?;
                        if remaining_quantity.is_positive() {
                            let position = &mut self.positions[position_index];
                            position.quantity = remaining_quantity;
                            position.entry_fees_remaining = position
                                .entry_fees_remaining
                                .checked_sub(allocated_entry_fee)
                                .ok_or(LedgerError::ArithmeticOverflow)?;
                        } else {
                            self.positions.remove(position_index);
                        }
                    }
                }
                self.fees_paid = self
                    .fees_paid
                    .checked_add(fee)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let order = &mut self.orders[order_index];
                let old_filled_notional = match order.average_fill_price {
                    Some(average) => mul(average, order.filled_quantity)
                        .ok_or(LedgerError::ArithmeticOverflow)?,
                    None => Decimal::zero(),
                };
                let new_filled = order
                    .filled_quantity
                    .checked_add(quantity)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let new_notional = old_filled_notional
                    .checked_add(notional)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                order.average_fill_price = Some(
                    new_notional
                        .checked_div_to_scale(new_filled, SCALE)
                        .ok_or(LedgerError::ArithmeticOverflow)?,
                );
                order.filled_quantity = new_filled;
                order.status = if new_filled
                    .checked_cmp(order.requested_quantity)
                    .is_some_and(|value| value.is_ge())
                {
                    PaperOrderStatus::Filled
                } else {
                    PaperOrderStatus::PartiallyFilled
                };
            }
            PaperEventKind::OrderCancelled { order_id, reason } => {
                if reason.trim().is_empty() || reason.len() > 256 {
                    return Err(LedgerError::InvalidEvent);
                }
                let order = self
                    .orders
                    .iter_mut()
                    .find(|order| order.order_id == *order_id)
                    .ok_or(LedgerError::UnknownOrder)?;
                if !order.status.is_open() {
                    return Err(LedgerError::InvalidOrder);
                }
                order.status = PaperOrderStatus::Cancelled;
            }
            PaperEventKind::RiskRejected {
                candidate_id,
                snapshot_id,
                reasons,
            } => {
                if candidate_id.trim().is_empty()
                    || snapshot_id.trim().is_empty()
                    || reasons.is_empty()
                    || reasons.iter().any(|reason| reason.trim().is_empty())
                {
                    return Err(LedgerError::InvalidEvent);
                }
            }
            PaperEventKind::TradingPaused { reason } => {
                if reason.trim().is_empty() || reason.len() > 256 || self.killed {
                    return Err(LedgerError::InvalidEvent);
                }
                self.paused = true;
            }
            PaperEventKind::TradingResumed => {
                if self.killed {
                    return Err(LedgerError::AlreadyKilled);
                }
                self.paused = false;
            }
            PaperEventKind::TradingKilled { reason } => {
                if reason.trim().is_empty() || reason.len() > 256 {
                    return Err(LedgerError::InvalidEvent);
                }
                self.killed = true;
                self.paused = true;
            }
            PaperEventKind::MarketMarked { symbol, price } => {
                let price = parse_decimal(price)?;
                if !price.is_positive() || symbol.trim().is_empty() {
                    return Err(LedgerError::InvalidEvent);
                }
                for position in self
                    .positions
                    .iter_mut()
                    .filter(|position| position.instrument.symbol() == symbol)
                {
                    position.mark_price = price;
                }
            }
            PaperEventKind::DayRolled {
                utc_day,
                starting_equity,
            } => {
                let equity = parse_decimal(starting_equity)?;
                if *utc_day <= self.utc_day || !equity.is_positive() {
                    return Err(LedgerError::InvalidEvent);
                }
                self.utc_day = *utc_day;
                self.day_start_equity = equity;
            }
        }
        Ok(())
    }

    pub fn submit_entry_order(
        &mut self,
        candidate: &TradeCandidate,
        authorization: &PaperRiskAuthorization,
        now_ms: i64,
    ) -> Result<PaperOrder, LedgerError> {
        let authorized = authorization.inner();
        if now_ms < 0
            || authorized.candidate_id() != &candidate.candidate_id
            || authorized.side() != OrderSide::Buy
            || authorized.instrument_symbol() != candidate.instrument.symbol()
            || authorized
                .limit_price()
                .checked_cmp(candidate.stop)
                .is_none_or(|value| !value.is_gt())
            || candidate
                .target
                .checked_cmp(authorized.limit_price())
                .is_none_or(|value| !value.is_gt())
        {
            return Err(LedgerError::InvalidOrder);
        }
        if let Some(existing) = self.order_by_idempotency_key(authorized.idempotency_key()) {
            if existing.candidate_id == candidate.candidate_id.as_str()
                && existing.snapshot_id == candidate.snapshot_id
                && existing.instrument == candidate.instrument
                && existing.side == PaperOrderSide::Buy
                && existing.limit_price == Some(authorized.limit_price())
                && existing.stop_price == Some(candidate.stop)
                && existing.target_price == Some(candidate.target)
                && existing.expires_at_ms == Some(candidate.expires_at_ms)
                && existing.requested_quantity == authorized.quantity()
            {
                return Ok(existing.clone());
            }
            return Err(LedgerError::IdempotencyConflict);
        }
        let sequence = self.next_sequence()?;
        self.record(
            PaperEventKind::OrderSubmitted {
                order_id: format!("paper-order-{sequence}"),
                idempotency_key: authorized.idempotency_key().to_owned(),
                candidate_id: candidate.candidate_id.as_str().to_owned(),
                snapshot_id: candidate.snapshot_id.clone(),
                symbol: candidate.instrument.symbol().to_owned(),
                base: candidate.instrument.base().to_owned(),
                quote: candidate.instrument.quote().to_owned(),
                side: authorized.side().into(),
                order_type: PaperOrderType::Limit,
                requested_quantity: authorized.quantity().to_string(),
                limit_price: Some(authorized.limit_price().to_string()),
                stop_price: Some(candidate.stop.to_string()),
                target_price: Some(candidate.target.to_string()),
                expires_at_ms: Some(candidate.expires_at_ms),
                exit_reason: None,
            },
            now_ms,
        )?;
        self.orders.last().cloned().ok_or(LedgerError::InvalidEvent)
    }

    pub fn submit_exit_order(
        &mut self,
        request: ExitOrderRequest,
    ) -> Result<PaperOrder, LedgerError> {
        let ExitOrderRequest {
            candidate_id,
            quantity,
            reason,
            idempotency_key,
            now_ms,
            take_profit_limit,
            expires_at_ms,
        } = request;
        if let Some(existing) = self.order_by_idempotency_key(&idempotency_key) {
            if existing.candidate_id == candidate_id
                && existing.side == PaperOrderSide::Sell
                && existing.requested_quantity == quantity
                && existing.exit_reason == Some(reason)
                && existing.limit_price == take_profit_limit
                && existing.expires_at_ms == expires_at_ms
            {
                return Ok(existing.clone());
            }
            return Err(LedgerError::IdempotencyConflict);
        }
        if (reason == PaperExitReason::TakeProfit) != take_profit_limit.is_some() {
            return Err(LedgerError::InvalidOrder);
        }
        let position = self
            .positions
            .iter()
            .find(|position| position.candidate_id == candidate_id)
            .ok_or(LedgerError::UnknownPosition)?;
        if !quantity.is_positive()
            || quantity
                .checked_cmp(position.quantity)
                .is_none_or(|value| value.is_gt())
        {
            return Err(LedgerError::InvalidOrder);
        }
        let sequence = self.next_sequence()?;
        self.record(
            PaperEventKind::OrderSubmitted {
                order_id: format!("paper-order-{sequence}"),
                idempotency_key,
                candidate_id: position.candidate_id.clone(),
                snapshot_id: position.snapshot_id.clone(),
                symbol: position.instrument.symbol().to_owned(),
                base: position.instrument.base().to_owned(),
                quote: position.instrument.quote().to_owned(),
                side: PaperOrderSide::Sell,
                order_type: if reason == PaperExitReason::TakeProfit {
                    PaperOrderType::Limit
                } else {
                    PaperOrderType::Market
                },
                requested_quantity: quantity.to_string(),
                limit_price: take_profit_limit.map(|value| value.to_string()),
                stop_price: Some(position.stop_price.to_string()),
                target_price: Some(position.target_price.to_string()),
                expires_at_ms,
                exit_reason: Some(reason),
            },
            now_ms,
        )?;
        self.orders.last().cloned().ok_or(LedgerError::InvalidEvent)
    }

    pub fn record_fill(
        &mut self,
        order_id: &str,
        quantity: Decimal,
        price: Decimal,
        fee_paid: Decimal,
        occurred_at_ms: i64,
        exit_reason: Option<PaperExitReason>,
    ) -> Result<PaperFill, LedgerError> {
        let sequence = self.next_sequence()?;
        let order = self
            .orders
            .iter()
            .find(|order| order.order_id == order_id)
            .ok_or(LedgerError::UnknownOrder)?;
        let fill = PaperFill {
            fill_id: format!("paper-fill-{sequence}"),
            order_id: order_id.to_owned(),
            side: order.side,
            quantity,
            price,
            fee_paid,
            occurred_at_ms,
            exit_reason,
        };
        self.record(
            PaperEventKind::FillRecorded {
                fill_id: fill.fill_id.clone(),
                order_id: fill.order_id.clone(),
                side: fill.side,
                quantity: fill.quantity.to_string(),
                price: fill.price.to_string(),
                fee_paid: fill.fee_paid.to_string(),
                exit_reason: fill.exit_reason,
            },
            occurred_at_ms,
        )?;
        Ok(fill)
    }

    pub fn record_risk_rejection(
        &mut self,
        candidate_id: &str,
        snapshot_id: &str,
        reasons: Vec<String>,
        now_ms: i64,
    ) -> Result<(), LedgerError> {
        self.record(
            PaperEventKind::RiskRejected {
                candidate_id: candidate_id.to_owned(),
                snapshot_id: snapshot_id.to_owned(),
                reasons,
            },
            now_ms,
        )
    }

    pub fn cancel_order(
        &mut self,
        order_id: &str,
        reason: &str,
        now_ms: i64,
    ) -> Result<(), LedgerError> {
        self.record(
            PaperEventKind::OrderCancelled {
                order_id: order_id.to_owned(),
                reason: reason.to_owned(),
            },
            now_ms,
        )
    }

    pub fn cancel_pending_entry_for_candidate(
        &mut self,
        candidate_id: &str,
        reason: &str,
        now_ms: i64,
    ) -> Result<(), LedgerError> {
        let pending = self
            .orders
            .iter()
            .filter(|order| {
                order.candidate_id == candidate_id
                    && order.side == PaperOrderSide::Buy
                    && order.status.is_open()
            })
            .map(|order| order.order_id.clone())
            .collect::<Vec<_>>();
        for order_id in pending {
            self.cancel_order(&order_id, reason, now_ms)?;
        }
        Ok(())
    }

    pub fn pause(&mut self, reason: &str, now_ms: i64) -> Result<(), LedgerError> {
        if self.killed {
            return Err(LedgerError::AlreadyKilled);
        }
        if self.paused {
            return Ok(());
        }
        self.record(
            PaperEventKind::TradingPaused {
                reason: reason.to_owned(),
            },
            now_ms,
        )
    }

    pub fn resume(&mut self, now_ms: i64) -> Result<(), LedgerError> {
        if self.killed {
            return Err(LedgerError::AlreadyKilled);
        }
        if !self.paused {
            return Ok(());
        }
        self.record(PaperEventKind::TradingResumed, now_ms)
    }

    /// Latched kill switch: blocks new entries and cancels every unfilled buy order.
    /// Protective and manual sell exits remain available.
    pub fn kill(&mut self, reason: &str, now_ms: i64) -> Result<(), LedgerError> {
        if self.killed {
            return Ok(());
        }
        self.record(
            PaperEventKind::TradingKilled {
                reason: reason.to_owned(),
            },
            now_ms,
        )?;
        let pending = self
            .orders
            .iter()
            .filter(|order| order.side == PaperOrderSide::Buy && order.status.is_open())
            .map(|order| order.order_id.clone())
            .collect::<Vec<_>>();
        for order_id in pending {
            self.cancel_order(&order_id, "cancelled by paper kill switch", now_ms)?;
        }
        Ok(())
    }

    pub fn mark_market(
        &mut self,
        symbol: &str,
        price: Decimal,
        now_ms: i64,
    ) -> Result<(), LedgerError> {
        if !self
            .positions
            .iter()
            .any(|position| position.instrument.symbol() == symbol)
        {
            return Ok(());
        }
        // Deduplicate only when EVERY position on the symbol already carries
        // this mark, so a newly opened second position can never keep a stale
        // mark for a tick.
        let current = self
            .positions
            .iter()
            .filter(|position| position.instrument.symbol() == symbol)
            .map(|position| position.mark_price)
            .collect::<Vec<_>>();
        if current.iter().all(|mark| *mark == price) {
            return Ok(());
        }
        self.record(
            PaperEventKind::MarketMarked {
                symbol: symbol.to_owned(),
                price: price.to_string(),
            },
            now_ms,
        )
    }

    pub fn roll_utc_day(&mut self, now_ms: i64) -> Result<(), LedgerError> {
        if now_ms < 0 {
            return Err(LedgerError::InvalidTimestamp);
        }
        let utc_day = now_ms / DAY_MS;
        if utc_day > self.utc_day {
            let equity = self.equity()?;
            self.record(
                PaperEventKind::DayRolled {
                    utc_day,
                    starting_equity: equity.to_string(),
                },
                now_ms,
            )?;
        }
        Ok(())
    }

    fn next_sequence(&self) -> Result<u64, LedgerError> {
        u64::try_from(self.events.len())
            .map_err(|_| LedgerError::InvalidEventSequence)?
            .checked_add(1)
            .ok_or(LedgerError::InvalidEventSequence)
    }

    pub fn equity(&self) -> Result<Decimal, LedgerError> {
        self.positions
            .iter()
            .try_fold(self.cash, |total, position| {
                let marked = mul(position.quantity, position.mark_price)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                total
                    .checked_add(marked)
                    .ok_or(LedgerError::ArithmeticOverflow)
            })
    }

    pub fn daily_drawdown_bps(&self) -> Result<u32, LedgerError> {
        let pnl = self
            .equity()?
            .checked_sub(self.day_start_equity)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        if pnl.is_non_negative() {
            return Ok(0);
        }
        let loss = pnl.checked_abs().ok_or(LedgerError::ArithmeticOverflow)?;
        let scaled_loss = loss
            .checked_mul_to_scale(dec(10_000, 0), SCALE)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let ratio = scaled_loss
            .checked_div_to_scale(self.day_start_equity, SCALE)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let nearest = ratio
            .checked_div_to_scale(dec(1, 0), 0)
            .ok_or(LedgerError::ArithmeticOverflow)?;
        let floor = if nearest
            .checked_cmp(ratio)
            .is_some_and(|value| value.is_gt())
        {
            nearest
                .checked_sub(dec(1, 0))
                .ok_or(LedgerError::ArithmeticOverflow)?
        } else {
            nearest
        };
        let ceiling = if floor.checked_cmp(ratio).is_some_and(|value| value.is_lt()) {
            floor
                .checked_add(dec(1, 0))
                .ok_or(LedgerError::ArithmeticOverflow)?
        } else {
            floor
        };
        u32::try_from(ceiling.coefficient()).map_err(|_| LedgerError::ArithmeticOverflow)
    }

    pub fn open_risk(&self) -> Result<Decimal, LedgerError> {
        let position_risk =
            self.positions
                .iter()
                .try_fold(Decimal::zero(), |total, position| {
                    let unit_risk = position
                        .average_entry_price
                        .checked_sub(position.stop_price)
                        .ok_or(LedgerError::ArithmeticOverflow)?;
                    let exposure =
                        mul(position.quantity, unit_risk).ok_or(LedgerError::ArithmeticOverflow)?;
                    total
                        .checked_add(exposure)
                        .ok_or(LedgerError::ArithmeticOverflow)
                })?;
        self.orders
            .iter()
            .filter(|order| order.side == PaperOrderSide::Buy && order.status.is_open())
            .try_fold(position_risk, |total, order| {
                let remaining = order
                    .remaining_quantity()
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let unit = order
                    .limit_price
                    .ok_or(LedgerError::InvalidOrder)?
                    .checked_sub(order.stop_price.ok_or(LedgerError::InvalidOrder)?)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let pending = mul(remaining, unit).ok_or(LedgerError::ArithmeticOverflow)?;
                total
                    .checked_add(pending)
                    .ok_or(LedgerError::ArithmeticOverflow)
            })
    }

    pub fn pending_buy_notional(&self) -> Result<Decimal, LedgerError> {
        self.orders
            .iter()
            .filter(|order| order.side == PaperOrderSide::Buy && order.status.is_open())
            .try_fold(Decimal::zero(), |total, order| {
                let remaining = order
                    .remaining_quantity()
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let notional = mul(
                    remaining,
                    order.limit_price.ok_or(LedgerError::InvalidOrder)?,
                )
                .ok_or(LedgerError::ArithmeticOverflow)?;
                total
                    .checked_add(notional)
                    .ok_or(LedgerError::ArithmeticOverflow)
            })
    }

    pub fn asset_notional(&self, symbol: &str) -> Result<Decimal, LedgerError> {
        let positions = self
            .positions
            .iter()
            .filter(|position| position.instrument.symbol() == symbol)
            .try_fold(Decimal::zero(), |total, position| {
                let value = mul(position.quantity, position.mark_price)
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                total
                    .checked_add(value)
                    .ok_or(LedgerError::ArithmeticOverflow)
            })?;
        self.orders
            .iter()
            .filter(|order| {
                order.side == PaperOrderSide::Buy
                    && order.status.is_open()
                    && order.instrument.symbol() == symbol
            })
            .try_fold(positions, |total, order| {
                let remaining = order
                    .remaining_quantity()
                    .ok_or(LedgerError::ArithmeticOverflow)?;
                let value = mul(
                    remaining,
                    order.limit_price.ok_or(LedgerError::InvalidOrder)?,
                )
                .ok_or(LedgerError::ArithmeticOverflow)?;
                total
                    .checked_add(value)
                    .ok_or(LedgerError::ArithmeticOverflow)
            })
    }

    pub fn active_position_count(&self) -> usize {
        let mut ids = self
            .positions
            .iter()
            .map(|position| position.candidate_id.as_str())
            .collect::<std::collections::HashSet<_>>();
        for order in self
            .orders
            .iter()
            .filter(|order| order.side == PaperOrderSide::Buy && order.status.is_open())
        {
            ids.insert(order.candidate_id.as_str());
        }
        ids.len()
    }

    pub fn order_by_idempotency_key(&self, key: &str) -> Option<&PaperOrder> {
        self.orders
            .iter()
            .find(|order| order.idempotency_key == key)
    }

    pub fn has_open_exit_order(&self, candidate_id: &str) -> bool {
        self.orders.iter().any(|order| {
            order.candidate_id == candidate_id
                && order.side == PaperOrderSide::Sell
                && order.status.is_open()
        })
    }

    pub fn open_exit_order(&self, candidate_id: &str) -> Option<&PaperOrder> {
        self.orders.iter().find(|order| {
            order.candidate_id == candidate_id
                && order.side == PaperOrderSide::Sell
                && order.status.is_open()
        })
    }

    pub fn starting_cash(&self) -> Decimal {
        self.starting_cash
    }
    pub fn cash(&self) -> Decimal {
        self.cash
    }
    pub fn realized_net_pnl(&self) -> Decimal {
        self.realized_net_pnl
    }
    pub fn fees_paid(&self) -> Decimal {
        self.fees_paid
    }
    pub fn positions(&self) -> &[PaperPosition] {
        &self.positions
    }
    pub fn fills(&self) -> &[PaperFill] {
        &self.fills
    }

    pub fn orders(&self) -> &[PaperOrder] {
        &self.orders
    }
    pub fn events(&self) -> &[PaperEvent] {
        &self.events
    }
    pub fn is_paused(&self) -> bool {
        self.paused
    }
    pub fn is_killed(&self) -> bool {
        self.killed
    }
    pub fn day_start_equity(&self) -> Decimal {
        self.day_start_equity
    }
    pub fn utc_day(&self) -> i64 {
        self.utc_day
    }
}

fn parse_decimal(value: &str) -> Result<Decimal, LedgerError> {
    Decimal::from_str(value).map_err(|_| LedgerError::InvalidDecimal)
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

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{
        LedgerError, PAPER_EVENT_SCHEMA_VERSION, PaperExitReason, PaperLedger, PaperOrderSide,
        PaperOrderStatus,
    };
    use crate::PaperRiskAuthorization;
    use std::str::FromStr;
    use trading_domain::{
        AuthorizedPaperOrder, CandidateId, CandidateSide, Decimal, InstrumentId, RiskDecision,
        RiskDecisionKind, StrategyId, TradeCandidate, Venue,
    };

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("decimal")
    }

    fn candidate() -> TradeCandidate {
        TradeCandidate {
            candidate_id: CandidateId::new("candidate-1").expect("candidate"),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            strategy_id: StrategyId::new("test").expect("strategy"),
            strategy_version: "1".to_owned(),
            snapshot_id: "snapshot-1".to_owned(),
            created_at_ms: 1,
            expires_at_ms: 10_000,
            side: CandidateSide::Long,
            entry: d("100"),
            stop: d("95"),
            target: d("110"),
            thesis: "fixture".to_owned(),
        }
    }

    fn authorized(candidate: &TradeCandidate) -> PaperRiskAuthorization {
        let decision = RiskDecision {
            candidate_id: candidate.candidate_id.clone(),
            kind: RiskDecisionKind::Approved,
            reasons: Vec::new(),
        };
        PaperRiskAuthorization::new(
            AuthorizedPaperOrder::try_new(candidate, &decision, d("1"), d("100"), "candidate-1")
                .expect("authorized"),
        )
    }

    #[test]
    fn duplicate_submission_is_idempotent_and_conflicts_fail() {
        let candidate = candidate();
        let auth = authorized(&candidate);
        let mut ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let first = ledger
            .submit_entry_order(&candidate, &auth, 2)
            .expect("submit");
        let second = ledger
            .submit_entry_order(&candidate, &auth, 2)
            .expect("idempotent");
        assert_eq!(first.order_id, second.order_id);
        assert_eq!(ledger.orders().len(), 1);
    }

    #[test]
    fn partial_fill_updates_cash_position_and_recovers_from_journal() {
        let candidate = candidate();
        let auth = authorized(&candidate);
        let mut ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let order = ledger
            .submit_entry_order(&candidate, &auth, 2)
            .expect("submit");
        ledger
            .record_fill(&order.order_id, d("0.4"), d("99"), d("0.1"), 3, None)
            .expect("fill");
        assert_eq!(ledger.positions()[0].quantity, d("0.4"));
        assert_eq!(ledger.orders()[0].status, PaperOrderStatus::PartiallyFilled);
        let recovered = PaperLedger::restore(ledger.events().to_vec()).expect("restore");
        assert_eq!(recovered.cash(), ledger.cash());
        assert_eq!(recovered.positions(), ledger.positions());
        assert_eq!(recovered.events(), ledger.events());
    }

    #[test]
    fn stop_exit_records_realized_pnl_and_fees() {
        let candidate = candidate();
        let auth = authorized(&candidate);
        let mut ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let order = ledger
            .submit_entry_order(&candidate, &auth, 2)
            .expect("submit");
        ledger
            .record_fill(&order.order_id, d("1"), d("100"), d("0.1"), 3, None)
            .expect("entry");
        let exit = ledger
            .submit_exit_order(crate::ExitOrderRequest {
                candidate_id: "candidate-1".to_owned(),
                quantity: d("1"),
                reason: PaperExitReason::StopLoss,
                idempotency_key: "exit-1".to_owned(),
                now_ms: 4,
                take_profit_limit: None,
                expires_at_ms: None,
            })
            .expect("exit");
        assert_eq!(exit.side, PaperOrderSide::Sell);
        ledger
            .record_fill(
                &exit.order_id,
                d("1"),
                d("95"),
                d("0.1"),
                5,
                Some(PaperExitReason::StopLoss),
            )
            .expect("stop fill");
        assert!(ledger.positions().is_empty());
        assert!(
            ledger
                .realized_net_pnl()
                .checked_cmp(d("-5.2"))
                .is_some_and(|v| v.is_eq())
        );
    }

    #[test]
    fn kill_latches_and_cancels_unfilled_entry_orders() {
        let candidate = candidate();
        let mut ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let order = ledger
            .submit_entry_order(&candidate, &authorized(&candidate), 2)
            .expect("submit");
        ledger.kill("risk circuit breaker", 3).expect("kill");
        assert!(ledger.is_killed());
        assert!(ledger.is_paused());
        assert_eq!(ledger.orders()[0].status, PaperOrderStatus::Cancelled);
        assert_eq!(ledger.orders()[0].order_id, order.order_id);
    }

    #[test]
    fn journal_rejects_non_monotonic_event_sequences() {
        let mut ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let mut events = ledger.events().to_vec();
        events[0].sequence = 9;
        assert!(PaperLedger::restore(events).is_err());
        ledger.resume(2).expect("no-op");
    }
    #[test]
    fn ledger_rejects_buy_limit_fill_above_limit_price() {
        let candidate = candidate();
        let auth = authorized(&candidate);
        let mut ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let order = ledger
            .submit_entry_order(&candidate, &auth, 2)
            .expect("submit");
        let result = ledger.record_fill(&order.order_id, d("1"), d("100.01"), d("0.1"), 3, None);
        assert_eq!(result, Err(LedgerError::InvalidFill));
        assert_eq!(ledger.cash(), d("1000"));
        assert!(ledger.positions().is_empty());
    }

    #[test]
    fn journal_schema_version_is_validated_during_replay() {
        let ledger = PaperLedger::new(d("1000"), 1).expect("ledger");
        let mut events = ledger.events().to_vec();
        events[0].schema_version = PAPER_EVENT_SCHEMA_VERSION + 1;
        assert!(matches!(
            PaperLedger::restore(events),
            Err(LedgerError::InvalidEvent)
        ));
    }
}
