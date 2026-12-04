#![forbid(unsafe_code)]

//! Deterministic, historical-only replay and research reporting.
//!
//! The engine is synchronous and pure with respect to external I/O. Applications
//! must execute large replays on a bounded blocking/CPU worker pool rather than
//! on an async runtime executor thread.

mod dataset;
mod engine;

pub use dataset::{
    ChronologicalSplit, DatasetError, DatasetManifest, FrozenDataset, MAX_CSV_BYTES,
    MAX_DATASET_BARS, WalkForwardWindow, parse_ohlcv_csv, walk_forward_windows,
};
pub use engine::{
    BacktestConfig, BacktestError, BacktestMetrics, BacktestReport, CompletedTrade,
    EquityPoint, ExecutionModel, ExitReason, FillPhase, FillReason, FillSide,
    OpenPositionSummary, OrderOutcome, SimulatedFill, UnfilledReason,
    render_report_text, run_backtest, run_backtest_segment, run_backtest_window,
    run_parameter_sensitivity, run_walk_forward,
};
