#![allow(clippy::expect_used)]

//! Route tests for the local read-only API using a deterministic fake state.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use desk_api::{ApiConfig, ApiError, DeskState, build_router};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use desk_api::dto::{
    FillDto, HealthDto, ModeDto, OrderDto, PortfolioDto, PositionDto, RiskStatusDto,
};

struct FakeState;

#[async_trait::async_trait]
impl DeskState for FakeState {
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
        Ok(PortfolioDto {
            cash: "100".to_owned(),
            equity: "100".to_owned(),
            realized_net_pnl: "0".to_owned(),
            open_positions: 1,
            paused: false,
            killed: false,
        })
    }

    async fn positions(&self) -> Result<Vec<PositionDto>, ApiError> {
        Ok(vec![PositionDto {
            candidate_id: "candidate-1".to_owned(),
            instrument_symbol: "BTC/USD".to_owned(),
            quantity: "1".to_owned(),
            mark_price: "100".to_owned(),
            average_entry_price: Some("99".to_owned()),
            stop_price: "95".to_owned(),
            target_price: "110".to_owned(),
            pending_exit: false,
        }])
    }

    async fn orders(&self) -> Result<Vec<OrderDto>, ApiError> {
        Ok(vec![OrderDto {
            order_id: "paper-order-1".to_owned(),
            candidate_id: "candidate-1".to_owned(),
            instrument_symbol: "BTC/USD".to_owned(),
            side: "Buy".to_owned(),
            order_type: "Limit".to_owned(),
            status: "Filled".to_owned(),
            requested_quantity: "1".to_owned(),
            filled_quantity: "1".to_owned(),
            limit_price: Some("100".to_owned()),
            stop_price: None,
            target_price: None,
            expires_at_ms: Some(60_000),
            exit_reason: None,
        }])
    }

    async fn fills(&self) -> Result<Vec<FillDto>, ApiError> {
        Ok(vec![FillDto {
            fill_id: "paper-fill-1".to_owned(),
            order_id: "paper-order-1".to_owned(),
            candidate_id: "candidate-1".to_owned(),
            instrument_symbol: "BTC/USD".to_owned(),
            side: "Buy".to_owned(),
            quantity: "1".to_owned(),
            price: "100".to_owned(),
            fee: "0.4".to_owned(),
            filled_at_ms: 2_100,
            exit_reason: None,
        }])
    }

    async fn risk_status(&self) -> Result<RiskStatusDto, ApiError> {
        Ok(RiskStatusDto {
            paused: false,
            killed: false,
            max_trade_risk_bps: 100,
            max_open_risk_bps: 300,
            daily_loss_limit_bps: 500,
            max_single_asset_notional_bps: 2_000,
            max_positions: 4,
            minimum_notional: "5".to_owned(),
            max_spread_bps: 100,
        })
    }
}

async fn get_json(uri: &str) -> (StatusCode, Value) {
    let app = build_router(Arc::new(FakeState));
    let response = app
        .oneshot(
            Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value = serde_json::from_slice(&bytes).expect("json body");
    (status, value)
}

#[tokio::test]
async fn health_and_mode_report_the_research_only_posture() {
    let (status, health) = get_json("/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(health["status"], "ok");
    assert_eq!(health["exchange_credentials"], "not required");

    let (status, mode) = get_json("/api/mode").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mode["live_trading"], "unavailable in this build");
    assert_eq!(mode["simulated_execution_permitted"], false);
}

#[tokio::test]
async fn portfolio_orders_fills_and_risk_are_typed_json() {
    let (status, portfolio) = get_json("/api/portfolio").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(portfolio["cash"], "100");
    assert_eq!(portfolio["open_positions"], 1);

    let (status, positions) = get_json("/api/positions").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(positions[0]["instrument_symbol"], "BTC/USD");

    let (status, orders) = get_json("/api/orders").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(orders[0]["status"], "Filled");

    let (status, fills) = get_json("/api/fills").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fills[0]["price"], "100");

    let (status, risk) = get_json("/api/risk").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(risk["max_trade_risk_bps"], 100);
}

#[tokio::test]
async fn unknown_routes_return_not_found() {
    let app = build_router(Arc::new(FakeState));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/unknown")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[test]
fn bind_configuration_rejects_non_loopback_addresses() {
    assert!(ApiConfig::default().socket_address().is_ok());
    let wide = ApiConfig {
        bind_address: "0.0.0.0".to_owned(),
        ..ApiConfig::default()
    };
    assert!(wide.socket_address().is_err());
    let broken = ApiConfig {
        bind_address: "not an address".to_owned(),
        ..ApiConfig::default()
    };
    assert!(broken.socket_address().is_err());
}
