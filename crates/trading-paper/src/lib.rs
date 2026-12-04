#![forbid(unsafe_code)]

//! Local-only spot paper portfolio, deterministic risk gates and simulated fills.
//! This crate has no exchange client, account credentials, private endpoint,
//! order-entry API or live-trading type.

mod executor;
mod journal;
mod ledger;
mod risk;
mod session;

pub use executor::{MarketProcessingResult, PaperBroker, PaperError, SubmitOutcome};
pub use journal::{JournalError, MAX_JOURNAL_BYTES, PaperJournalStore};
pub use ledger::{
    ExitOrderRequest, LedgerError, PAPER_EVENT_SCHEMA_VERSION, PaperEvent, PaperEventKind,
    PaperExitReason, PaperFill, PaperLedger, PaperOrder, PaperOrderSide, PaperOrderStatus,
    PaperOrderType, PaperPosition,
};
pub use risk::{
    ExecutionAssumptions, PaperConfig, PaperRiskAuthorization, RiskAssessment, RiskConfigError,
    RiskEngine, RiskRejection, RiskSizing,
};
pub use session::{PaperSession, PaperSessionError};
