//! Read-only HTTP routes for the local dashboard API.

use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::routing::get;

use crate::dto::{FillDto, HealthDto, ModeDto, OrderDto, PortfolioDto, PositionDto, RiskStatusDto};
use crate::error::ApiError;
use crate::state::DeskState;

/// Shared router state type.
pub type SharedState = Arc<dyn DeskState>;

/// Build the API router over a desk-state implementation.
pub fn build_router(state: SharedState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/health", get(health))
        .route("/api/mode", get(mode))
        .route("/api/portfolio", get(portfolio))
        .route("/api/positions", get(positions))
        .route("/api/orders", get(orders))
        .route("/api/fills", get(fills))
        .route("/api/risk", get(risk_status))
        .with_state(state)
}

async fn health(State(state): State<SharedState>) -> Result<axum::Json<HealthDto>, ApiError> {
    Ok(axum::Json(state.health().await?))
}

async fn mode(State(state): State<SharedState>) -> Result<axum::Json<ModeDto>, ApiError> {
    Ok(axum::Json(state.mode().await?))
}

async fn portfolio(State(state): State<SharedState>) -> Result<axum::Json<PortfolioDto>, ApiError> {
    Ok(axum::Json(state.portfolio().await?))
}

async fn positions(
    State(state): State<SharedState>,
) -> Result<axum::Json<Vec<PositionDto>>, ApiError> {
    Ok(axum::Json(state.positions().await?))
}

async fn orders(State(state): State<SharedState>) -> Result<axum::Json<Vec<OrderDto>>, ApiError> {
    Ok(axum::Json(state.orders().await?))
}

async fn fills(State(state): State<SharedState>) -> Result<axum::Json<Vec<FillDto>>, ApiError> {
    Ok(axum::Json(state.fills().await?))
}

async fn risk_status(
    State(state): State<SharedState>,
) -> Result<axum::Json<RiskStatusDto>, ApiError> {
    Ok(axum::Json(state.risk_status().await?))
}
