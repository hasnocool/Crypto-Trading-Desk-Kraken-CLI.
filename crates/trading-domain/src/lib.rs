#![forbid(unsafe_code)]

//! Stable domain contracts shared by the application.
//!
//! This crate intentionally has no exchange, network, database, or LLM client.
//! It defines validated values and messages; adapters and application services
//! live in separate crates.

mod audit;
mod candidate;
mod decimal;
mod fill;
mod market;
mod safety;

pub use audit::{AuditActor, AuditCategory, AuditEvent, AuditEventError};
pub use candidate::{
    CandidateError, CandidateId, CandidateSide, RiskDecision, RiskDecisionKind, StrategyId,
    TradeCandidate,
};
pub use decimal::{Decimal, DecimalError};
pub use fill::{FillError, FillId, PaperFill};
pub use market::{
    DataQuality, InstrumentError, InstrumentId, MarketSnapshot, MarketSnapshotError, Venue,
};
pub use safety::{
    AuthorizedPaperOrder, ExecutionMode, OrderSide, PaperOrderAuthorizationError, RiskLimits,
    RiskLimitsError,
};
