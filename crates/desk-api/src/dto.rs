//! Machine-readable DTOs for the local API. Domain types are never exposed
//! directly so schema evolution stays explicit and testable.

use serde::Serialize;
use trading_domain::{Decimal, ExecutionMode};

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct HealthDto {
    pub status: &'static str,
    pub runtime_mode: String,
    pub exchange_adapter: &'static str,
    pub agent_orchestration: &'static str,
    pub order_execution: &'static str,
    pub exchange_credentials: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ModeDto {
    pub mode: String,
    pub simulated_execution_permitted: bool,
    pub live_trading: &'static str,
}

impl ModeDto {
    pub fn research() -> Self {
        Self {
            mode: format!("{:?}", ExecutionMode::Research),
            simulated_execution_permitted: ExecutionMode::Research.permits_simulated_execution(),
            live_trading: "unavailable in this build",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PortfolioDto {
    pub cash: String,
    pub equity: String,
    pub realized_net_pnl: String,
    pub open_positions: usize,
    pub paused: bool,
    pub killed: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PositionDto {
    pub candidate_id: String,
    pub instrument_symbol: String,
    pub quantity: String,
    pub mark_price: String,
    pub average_entry_price: Option<String>,
    pub stop_price: String,
    pub target_price: String,
    pub pending_exit: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct OrderDto {
    pub order_id: String,
    pub candidate_id: String,
    pub instrument_symbol: String,
    pub side: String,
    pub order_type: String,
    pub status: String,
    pub requested_quantity: String,
    pub filled_quantity: String,
    pub limit_price: Option<String>,
    pub stop_price: Option<String>,
    pub target_price: Option<String>,
    pub expires_at_ms: Option<i64>,
    pub exit_reason: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct FillDto {
    pub fill_id: String,
    pub order_id: String,
    pub candidate_id: String,
    pub instrument_symbol: String,
    pub side: String,
    pub quantity: String,
    pub price: String,
    pub fee: String,
    pub filled_at_ms: i64,
    pub exit_reason: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RiskStatusDto {
    pub paused: bool,
    pub killed: bool,
    pub max_trade_risk_bps: u32,
    pub max_open_risk_bps: u32,
    pub daily_loss_limit_bps: u32,
    pub max_single_asset_notional_bps: u32,
    pub max_positions: u16,
    pub minimum_notional: String,
    pub max_spread_bps: u16,
}

/// Render a domain decimal as an exact string for machine consumers.
pub fn decimal_string(value: Decimal) -> String {
    value.to_string()
}
