//! Typed errors for the paper adapter. The CLI's stable error categories are
//! preserved so callers never route on human-readable messages.

use std::fmt;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaperAdapterError {
    /// The CLI binary could not be spawned or the working environment was wrong.
    Process(String),
    /// The command did not finish inside its timeout. An order-like command
    /// that times out is ambiguous until state is reconciled.
    Timeout,
    /// Output exceeded the configured byte bound.
    OutputTooLarge,
    /// Exit code 0 but the payload was not a JSON object.
    MalformedResponse,
    /// A response was missing the `"mode":"paper"` marker, or carried a
    /// different mode. Fail closed: this never silently proceeds.
    NotPaperMode(String),
    /// The named workspace is missing, is not a paper workspace, or the
    /// identity check disagreed with the requested workspace.
    WorkspaceMismatch(String),
    /// Exit code 1: the CLI's own error envelope with its stable category.
    Api { category: String, message: String },
    /// Exit code 2: usage/validation error from the CLI's parser.
    Usage { message: String },
    /// A local input (pair, volume, price) was rejected before spawning.
    InvalidInput(&'static str),
    /// Decimal parsing of an exchange amount failed.
    InvalidAmount(String),
}

impl fmt::Display for PaperAdapterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Process(message) => write!(formatter, "kraken CLI process error: {message}"),
            Self::Timeout => formatter.write_str("kraken CLI command timed out"),
            Self::OutputTooLarge => {
                formatter.write_str("kraken CLI output exceeded the size bound")
            }
            Self::MalformedResponse => formatter.write_str("kraken CLI response was malformed"),
            Self::NotPaperMode(mode) => {
                write!(
                    formatter,
                    "kraken CLI response is not a paper response (mode={mode:?})"
                )
            }
            Self::WorkspaceMismatch(message) => {
                write!(
                    formatter,
                    "paper workspace identity check failed: {message}"
                )
            }
            Self::Api { category, message } => {
                write!(formatter, "kraken CLI error [{category}]: {message}")
            }
            Self::Usage { message } => write!(formatter, "kraken CLI usage error: {message}"),
            Self::InvalidInput(what) => write!(formatter, "invalid paper request: {what}"),
            Self::InvalidAmount(what) => write!(formatter, "invalid amount: {what}"),
        }
    }
}

impl std::error::Error for PaperAdapterError {}
