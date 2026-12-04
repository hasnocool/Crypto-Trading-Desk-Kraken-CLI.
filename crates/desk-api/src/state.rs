//! Desk state abstraction for the API plus its paper-session implementation.

use std::sync::Arc;

use tokio::sync::Mutex;
use trading_paper::{PaperConfig, PaperSession};

use crate::dto::{FillDto, HealthDto, ModeDto, OrderDto, PortfolioDto, PositionDto, RiskStatusDto};
use crate::error::ApiError;

/// Read-only views the API serves. Implementations must never expose
/// credentials and must fail closed when state is unavailable.
#[async_trait::async_trait]
pub trait DeskState: Send + Sync {
    async fn health(&self) -> Result<HealthDto, ApiError>;
    async fn mode(&self) -> Result<ModeDto, ApiError>;
    async fn portfolio(&self) -> Result<PortfolioDto, ApiError>;
    async fn positions(&self) -> Result<Vec<PositionDto>, ApiError>;
    async fn orders(&self) -> Result<Vec<OrderDto>, ApiError>;
    async fn fills(&self) -> Result<Vec<FillDto>, ApiError>;
    async fn risk_status(&self) -> Result<RiskStatusDto, ApiError>;
}

/// Desk state backed by a local paper-trading session journal.
pub struct PaperSessionState {
    session: Arc<Mutex<PaperSession>>,
}

impl PaperSessionState {
    pub fn new(session: Arc<Mutex<PaperSession>>) -> Self {
        Self { session }
    }
}

#[async_trait::async_trait]
impl DeskState for PaperSessionState {
    async fn health(&self) -> Result<HealthDto, ApiError> {
        Ok(HealthDto {
            status: "ok",
            runtime_mode: "research".to_owned(),
            exchange_adapter: "public market data only",
            agent_orchestration: "disabled in this surface",
            order_execution: "local paper simulation only",
            exchange_credentials: "not required",
        })
    }

    async fn mode(&self) -> Result<ModeDto, ApiError> {
        Ok(ModeDto::research())
    }

    async fn portfolio(&self) -> Result<PortfolioDto, ApiError> {
        let session = self.session.lock().await;
        let ledger = session.ledger();
        Ok(PortfolioDto {
            cash: ledger.cash().to_string(),
            equity: ledger
                .equity()
                .map_err(|_| ApiError::StateUnavailable)?
                .to_string(),
            realized_net_pnl: ledger.realized_net_pnl().to_string(),
            open_positions: ledger.active_position_count(),
            paused: ledger.is_paused(),
            killed: ledger.is_killed(),
        })
    }

    async fn positions(&self) -> Result<Vec<PositionDto>, ApiError> {
        let session = self.session.lock().await;
        let ledger = session.ledger();
        let positions = ledger
            .positions()
            .iter()
            .map(|position| PositionDto {
                candidate_id: position.candidate_id.clone(),
                instrument_symbol: position.instrument.symbol().to_owned(),
                quantity: position.quantity.to_string(),
                mark_price: position.mark_price.to_string(),
                average_entry_price: Some(position.average_entry_price.to_string()),
                stop_price: position.stop_price.to_string(),
                target_price: position.target_price.to_string(),
                pending_exit: ledger.has_open_exit_order(&position.candidate_id),
            })
            .collect::<Vec<_>>();
        Ok(positions)
    }

    async fn orders(&self) -> Result<Vec<OrderDto>, ApiError> {
        let session = self.session.lock().await;
        Ok(session
            .ledger()
            .orders()
            .iter()
            .map(|order| OrderDto {
                order_id: order.order_id.clone(),
                candidate_id: order.candidate_id.clone(),
                instrument_symbol: order.instrument.symbol().to_owned(),
                side: format!("{:?}", order.side),
                order_type: format!("{:?}", order.order_type),
                status: format!("{:?}", order.status),
                requested_quantity: order.requested_quantity.to_string(),
                filled_quantity: order.filled_quantity.to_string(),
                limit_price: order.limit_price.map(|value| value.to_string()),
                stop_price: order.stop_price.map(|value| value.to_string()),
                target_price: order.target_price.map(|value| value.to_string()),
                expires_at_ms: order.expires_at_ms,
                exit_reason: order.exit_reason.map(|reason| format!("{reason:?}")),
            })
            .collect())
    }

    async fn fills(&self) -> Result<Vec<FillDto>, ApiError> {
        let session = self.session.lock().await;
        let ledger = session.ledger();
        let orders = ledger.orders();
        Ok(ledger
            .fills()
            .iter()
            .filter_map(|fill| {
                let order = orders
                    .iter()
                    .find(|order| order.order_id == fill.order_id)?;
                Some(FillDto {
                    fill_id: fill.fill_id.clone(),
                    order_id: fill.order_id.clone(),
                    candidate_id: order.candidate_id.clone(),
                    instrument_symbol: order.instrument.symbol().to_owned(),
                    side: format!("{:?}", fill.side),
                    quantity: fill.quantity.to_string(),
                    price: fill.price.to_string(),
                    fee: fill.fee_paid.to_string(),
                    filled_at_ms: fill.occurred_at_ms,
                    exit_reason: fill.exit_reason.map(|reason| format!("{reason:?}")),
                })
            })
            .collect())
    }

    async fn risk_status(&self) -> Result<RiskStatusDto, ApiError> {
        let session = self.session.lock().await;
        let config = session.config();
        let PaperConfig {
            risk_limits,
            minimum_notional,
            max_spread_bps,
            ..
        } = config;
        let ledger = session.ledger();
        Ok(RiskStatusDto {
            paused: ledger.is_paused(),
            killed: ledger.is_killed(),
            max_trade_risk_bps: risk_limits.max_trade_risk_bps,
            max_open_risk_bps: risk_limits.max_open_risk_bps,
            daily_loss_limit_bps: risk_limits.daily_loss_limit_bps,
            max_single_asset_notional_bps: risk_limits.max_single_asset_notional_bps,
            max_positions: risk_limits.max_positions,
            minimum_notional: minimum_notional.to_string(),
            max_spread_bps,
        })
    }
}
