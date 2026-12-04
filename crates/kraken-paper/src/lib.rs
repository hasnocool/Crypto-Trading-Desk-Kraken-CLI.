//! Paper-only adapter for the official Kraken CLI.
//!
//! Every command in this crate drives Kraken's *local* spot paper workspace:
//! simulated money at live public prices, no API keys, no account, and no live
//! order path. The CLI's paper commands always report `"mode":"paper"`; this
//! adapter fails closed when that field is missing or wrong, verifies the
//! target workspace is really a paper workspace before mutations, and exposes
//! no way to construct a live order.
//!
//! Contract verified against kraken-cli 0.5.1 (see `docs/COMPATIBILITY.md`).

#![forbid(unsafe_code)]

pub mod client;
pub mod error;
pub mod models;
pub mod reconcile;

pub use client::{KrakenPaperClient, PaperClientConfig, PaperCommand};
pub use error::PaperAdapterError;
pub use models::{
    CancelReceipt, OrderReceipt, PaperBalance, PaperOrder, PaperTrade, WorkspaceCreateReceipt,
    WorkspaceStatus,
};
pub use reconcile::{ReconciliationReport, reconcile, reconcile_balances, reconcile_trades};

/// Program name of the official Kraken CLI.
pub const KRAKEN_CLI_PROGRAM: &str = "kraken";
/// The verified upstream CLI version this adapter was built against.
pub const VERIFIED_CLI_VERSION: &str = "0.5.1";
/// Every paper response must carry exactly this mode.
pub const PAPER_MODE: &str = "paper";
