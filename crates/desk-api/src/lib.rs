//! Local read-only JSON API for the Kraken AI Trading Desk dashboard.
//!
//! The first slice is strictly read-only: health, runtime mode, portfolio,
//! orders, fills, and risk status. State-changing endpoints arrive with the
//! local-session authorization work described in `docs/SECURITY.md`. The API
//! binds loopback by default and requires no credentials for this surface.

#![forbid(unsafe_code)]

use std::sync::Arc;

pub mod dto;
pub mod error;
pub mod routes;
pub mod state;

pub use dto::{FillDto, HealthDto, ModeDto, OrderDto, PortfolioDto, PositionDto, RiskStatusDto};
pub use error::ApiError;
pub use routes::build_router;
pub use state::{DeskState, PaperSessionState};

/// Loopback bind address used unless explicit configuration says otherwise.
pub const DEFAULT_BIND_ADDRESS: &str = "127.0.0.1";
/// Default local API port.
pub const DEFAULT_PORT: u16 = 8488;

/// Runtime configuration for the local API.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApiConfig {
    pub bind_address: String,
    pub port: u16,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            bind_address: DEFAULT_BIND_ADDRESS.to_owned(),
            port: DEFAULT_PORT,
        }
    }
}

impl ApiConfig {
    /// Rejects any bind address that is not loopback: public exposure is a
    /// separate, reviewed decision, not a configuration slip.
    pub fn validate(&self) -> Result<(), ApiError> {
        if self.bind_address != "127.0.0.1"
            && self.bind_address != "::1"
            && self.bind_address != "localhost"
        {
            return Err(ApiError::NonLoopbackBind);
        }
        Ok(())
    }

    pub fn socket_address(&self) -> Result<std::net::SocketAddr, ApiError> {
        self.validate()?;
        format!("{}:{}", self.bind_address, self.port)
            .parse()
            .map_err(|_| ApiError::InvalidBind)
    }
}

/// Serve the API on the configured loopback address. The caller owns shutdown.
pub async fn serve(
    config: ApiConfig,
    state: Arc<dyn DeskState>,
) -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind(config.socket_address()?).await?;
    axum::serve(listener, build_router(state)).await?;
    Ok(())
}
