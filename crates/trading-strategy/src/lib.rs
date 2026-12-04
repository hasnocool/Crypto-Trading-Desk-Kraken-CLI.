#![forbid(unsafe_code)]

//! Pure research-only baseline rules. No network, wall clock, authorization or execution.

mod baseline;

pub use baseline::{
    BaselineStrategy, StrategyConfig, StrategyError, StrategyEvaluation, StrategyFeatures,
    StrategySignal, evaluate_baseline,
};
