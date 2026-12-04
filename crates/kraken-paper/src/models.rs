//! Typed models parsed from the Kraken CLI's paper JSON responses.
//!
//! Amounts arrive as JSON numbers in receipts and status responses; workspace
//! balances arrive as decimal strings. Both are accepted explicitly and
//! converted into `trading_domain::Decimal`.

use std::str::FromStr;

use serde_json::Value;
use trading_domain::{Decimal, InstrumentId, Venue};

use crate::error::PaperAdapterError;

fn number(value: &Value) -> Option<Decimal> {
    match value {
        Value::Number(number) => number.as_f64().and_then(|float| {
            // Receipts carry ~7 significant digits; round-trip through the
            // shortest decimal string so the parsed value is exact.
            Decimal::from_str(&format!("{float}")).ok()
        }),
        Value::String(text) => Decimal::from_str(text).ok(),
        _ => None,
    }
}

fn required_number(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Decimal, PaperAdapterError> {
    object
        .get(key)
        .and_then(number)
        .ok_or(PaperAdapterError::InvalidAmount(key.to_owned()))
}

fn required_string(
    object: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<String, PaperAdapterError> {
    object
        .get(key)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
        .ok_or(PaperAdapterError::MalformedResponse)
}

/// A completed paper fill as reported by the CLI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperTrade {
    pub trade_id: String,
    pub order_id: String,
    pub pair: String,
    pub side: String,
    pub volume: Decimal,
    pub price: Decimal,
    pub fee: Decimal,
    pub cost: Decimal,
    pub status: String,
    pub time: String,
}

impl PaperTrade {
    pub(crate) fn from_value(value: &Value) -> Result<Self, PaperAdapterError> {
        let object = value
            .as_object()
            .ok_or(PaperAdapterError::MalformedResponse)?;
        Ok(Self {
            trade_id: required_string(object, "id")?,
            order_id: required_string(object, "order_id")?,
            pair: required_string(object, "pair")?,
            side: required_string(object, "side")?,
            volume: required_number(object, "volume")?,
            price: required_number(object, "price")?,
            fee: required_number(object, "fee")?,
            cost: required_number(object, "cost")?,
            status: required_string(object, "status")?,
            time: required_string(object, "time")?,
        })
    }

    /// Canonical instrument for a REST pair string such as `BTCUSD`.
    pub fn instrument(&self) -> Result<InstrumentId, PaperAdapterError> {
        instrument_from_pair(&self.pair)
    }
}

/// Convert a Kraken REST pair (`BTCUSD`, `XBTUSD`) into a canonical instrument.
pub fn instrument_from_pair(pair: &str) -> Result<InstrumentId, PaperAdapterError> {
    let normalized = pair.replace('/', "").to_ascii_uppercase();
    let (base, quote) = if let Some(rest) = normalized.strip_prefix("XBT") {
        ("BTC".to_owned(), rest.to_owned())
    } else {
        // USD is the quote for every pair this adapter trades; refuse anything
        // else rather than guessing.
        match normalized.strip_suffix("USD") {
            Some(base) if !base.is_empty() => (base.to_owned(), "USD".to_owned()),
            _ => return Err(PaperAdapterError::InvalidInput("unsupported pair")),
        }
    };
    InstrumentId::new(Venue::Kraken, format!("{base}/{quote}"), base, quote)
        .map_err(|_| PaperAdapterError::InvalidInput("unsupported pair"))
}

/// A resting paper limit order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperOrder {
    pub order_id: String,
    pub pair: String,
    pub side: String,
    pub order_type: String,
    pub volume: Decimal,
    pub price: Decimal,
    pub reserved_amount: Decimal,
    pub reserved_asset: String,
    pub created_at: String,
}

impl PaperOrder {
    pub(crate) fn from_value(value: &Value) -> Result<Self, PaperAdapterError> {
        let object = value
            .as_object()
            .ok_or(PaperAdapterError::MalformedResponse)?;
        Ok(Self {
            order_id: required_string(object, "id")?,
            pair: required_string(object, "pair")?,
            side: required_string(object, "side")?,
            order_type: required_string(object, "type")?,
            volume: required_number(object, "volume")?,
            price: required_number(object, "price")?,
            reserved_amount: required_number(object, "reserved_amount")?,
            reserved_asset: required_string(object, "reserved_asset")?,
            created_at: required_string(object, "created_at")?,
        })
    }
}

/// Receipt for a paper buy/sell command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OrderReceipt {
    pub action: String,
    pub trade_id: Option<String>,
    pub order_id: Option<String>,
    pub side: String,
    pub pair: String,
    pub volume: Decimal,
    pub price: Decimal,
    pub fee: Option<Decimal>,
    pub cost: Option<Decimal>,
    pub workspace: String,
}

impl OrderReceipt {
    pub(crate) fn from_value(value: &Value) -> Result<Self, PaperAdapterError> {
        let object = value
            .as_object()
            .ok_or(PaperAdapterError::MalformedResponse)?;
        Ok(Self {
            action: required_string(object, "action")?,
            trade_id: object
                .get("trade_id")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            order_id: object
                .get("order_id")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            side: required_string(object, "side")?,
            pair: required_string(object, "pair")?,
            volume: required_number(object, "volume")?,
            price: required_number(object, "price")?,
            fee: object.get("fee").and_then(number),
            cost: object.get("cost").and_then(number),
            workspace: required_string(object, "workspace")?,
        })
    }
}

/// Receipt for a paper cancel command.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CancelReceipt {
    pub cancelled: Vec<String>,
    pub workspace: String,
}

/// Workspace portfolio status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceStatus {
    pub workspace: String,
    pub starting_balance: Decimal,
    pub starting_currency: String,
    pub current_value: Decimal,
    pub unrealized_pnl: Decimal,
    pub total_trades: u64,
    pub open_orders: u64,
    pub fee_rate: Decimal,
    pub slippage_rate: Decimal,
}

impl WorkspaceStatus {
    pub(crate) fn from_value(value: &Value) -> Result<Self, PaperAdapterError> {
        let object = value
            .as_object()
            .ok_or(PaperAdapterError::MalformedResponse)?;
        Ok(Self {
            workspace: required_string(object, "workspace")?,
            starting_balance: required_number(object, "starting_balance")?,
            starting_currency: required_string(object, "starting_currency")?,
            current_value: required_number(object, "current_value")?,
            unrealized_pnl: required_number(object, "unrealized_pnl")?,
            total_trades: object
                .get("total_trades")
                .and_then(Value::as_u64)
                .ok_or(PaperAdapterError::MalformedResponse)?,
            open_orders: object
                .get("open_orders")
                .and_then(Value::as_u64)
                .ok_or(PaperAdapterError::MalformedResponse)?,
            fee_rate: required_number(object, "fee_rate")?,
            slippage_rate: required_number(object, "slippage_rate")?,
        })
    }
}

/// A single asset balance inside a paper workspace. Amounts are decimal
/// strings in the CLI's balance output.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperBalance {
    pub asset: String,
    pub total: Decimal,
    pub reserved: Decimal,
    pub available: Decimal,
}

/// Receipt for workspace creation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WorkspaceCreateReceipt {
    pub name: String,
    pub capital: Decimal,
    pub currency: String,
    pub fee_rate: Decimal,
    pub slippage_rate: Decimal,
}

impl WorkspaceCreateReceipt {
    pub(crate) fn from_value(value: &Value) -> Result<Self, PaperAdapterError> {
        let object = value
            .as_object()
            .ok_or(PaperAdapterError::MalformedResponse)?;
        Ok(Self {
            name: required_string(object, "name")?,
            capital: required_number(object, "capital")?,
            currency: required_string(object, "currency")?,
            fee_rate: required_number(object, "fee_rate")?,
            slippage_rate: required_number(object, "slippage_rate")?,
        })
    }
}

/// Parsed `paper history` response.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperHistory {
    pub trades: Vec<PaperTrade>,
    pub filled_count: u64,
    pub cancelled_count: u64,
}

/// Parsed `paper orders` response.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperOrders {
    pub orders: Vec<PaperOrder>,
    pub count: u64,
}
