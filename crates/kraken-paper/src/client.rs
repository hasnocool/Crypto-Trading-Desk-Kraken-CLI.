//! Process adapter for the Kraken CLI's paper commands.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use serde_json::{Map, Value};
use tokio::io::AsyncReadExt;
use tokio::process::Command;

use crate::error::PaperAdapterError;
use crate::models::{
    CancelReceipt, OrderReceipt, PaperBalance, PaperHistory, PaperOrders, PaperTrade,
    WorkspaceCreateReceipt, WorkspaceStatus,
};
use crate::{KRAKEN_CLI_PROGRAM, PAPER_MODE};

/// Default per-command timeout. Long enough for a live-price paper fill,
/// short enough that an operator is not left waiting forever.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);
/// Bound on any single command's stdout, mirroring the REST adapter's cap.
pub const MAX_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

/// Client configuration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PaperClientConfig {
    /// Executable to invoke; defaults to `kraken` from PATH.
    pub program: PathBuf,
    /// Paper workspace every command targets.
    pub workspace: String,
    /// Per-command timeout.
    pub timeout: Duration,
    /// Maximum stdout bytes accepted.
    pub max_output_bytes: usize,
}

impl PaperClientConfig {
    pub fn new(workspace: impl Into<String>) -> Self {
        Self {
            program: PathBuf::from(KRAKEN_CLI_PROGRAM),
            workspace: workspace.into(),
            timeout: DEFAULT_TIMEOUT,
            max_output_bytes: MAX_OUTPUT_BYTES,
        }
    }
}

/// Every command this adapter can run.
///
/// The enum deliberately has no live-order, funding, withdrawal, earn, or
/// futures variant: those code paths are unrepresentable, not merely
/// discouraged. `Display`/`to_args` emit argv arrays; no shell is involved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaperCommand {
    /// Create a funded paper workspace.
    CreateWorkspace {
        name: String,
        capital: String,
        currency: String,
        fee_rate: String,
        slippage_rate: String,
    },
    /// Market paper buy.
    MarketBuy { pair: String, volume: String },
    /// Market paper sell.
    MarketSell { pair: String, volume: String },
    /// Limit paper buy.
    LimitBuy {
        pair: String,
        volume: String,
        price: String,
    },
    /// Limit paper sell.
    LimitSell {
        pair: String,
        volume: String,
        price: String,
    },
    /// List open paper orders.
    Orders,
    /// Cancel one open paper order.
    Cancel { order_id: String },
    /// Cancel every open paper order.
    CancelAll,
    /// Filled paper trade history.
    History,
    /// Paper portfolio status.
    Status,
    /// Paper balances per asset.
    Balance,
}

impl PaperCommand {
    /// Validate a pair/volume/price triple before it ever reaches argv.
    fn check_pair(pair: &str) -> Result<(), PaperAdapterError> {
        let normalized = pair.trim();
        if normalized.is_empty() || normalized.len() > 32 {
            return Err(PaperAdapterError::InvalidInput("pair"));
        }
        if !normalized
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'/')
        {
            return Err(PaperAdapterError::InvalidInput("pair"));
        }
        Ok(())
    }

    fn check_amount(amount: &str) -> Result<(), PaperAdapterError> {
        let trimmed = amount.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(PaperAdapterError::InvalidInput("amount"));
        }
        if !trimmed
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'.')
        {
            return Err(PaperAdapterError::InvalidInput("amount"));
        }
        if !trimmed.contains(|byte: char| byte.is_ascii_digit()) {
            return Err(PaperAdapterError::InvalidInput("amount"));
        }
        Ok(())
    }

    /// Build the argv for this command. Never produces a live-order verb.
    pub fn to_args(&self) -> Result<Vec<String>, PaperAdapterError> {
        match self {
            Self::CreateWorkspace {
                name,
                capital,
                currency,
                fee_rate,
                slippage_rate,
            } => Ok(vec![
                "workspace".to_owned(),
                "create".to_owned(),
                name.clone(),
                "--capital".to_owned(),
                capital.clone(),
                "--currency".to_owned(),
                currency.clone(),
                "--mode".to_owned(),
                "paper".to_owned(),
                "--fee-rate".to_owned(),
                fee_rate.clone(),
                "--slippage-rate".to_owned(),
                slippage_rate.clone(),
                "-o".to_owned(),
                "json".to_owned(),
            ]),
            Self::MarketBuy { pair, volume } => {
                Self::check_pair(pair)?;
                Self::check_amount(volume)?;
                Ok(vec![
                    "paper".to_owned(),
                    "buy".to_owned(),
                    pair.clone(),
                    volume.clone(),
                    "--type".to_owned(),
                    "market".to_owned(),
                    "-o".to_owned(),
                    "json".to_owned(),
                ])
            }
            Self::MarketSell { pair, volume } => {
                Self::check_pair(pair)?;
                Self::check_amount(volume)?;
                Ok(vec![
                    "paper".to_owned(),
                    "sell".to_owned(),
                    pair.clone(),
                    volume.clone(),
                    "--type".to_owned(),
                    "market".to_owned(),
                    "-o".to_owned(),
                    "json".to_owned(),
                ])
            }
            Self::LimitBuy {
                pair,
                volume,
                price,
            } => {
                Self::check_pair(pair)?;
                Self::check_amount(volume)?;
                Self::check_amount(price)?;
                Ok(vec![
                    "paper".to_owned(),
                    "buy".to_owned(),
                    pair.clone(),
                    volume.clone(),
                    "--type".to_owned(),
                    "limit".to_owned(),
                    "--price".to_owned(),
                    price.clone(),
                    "-o".to_owned(),
                    "json".to_owned(),
                ])
            }
            Self::LimitSell {
                pair,
                volume,
                price,
            } => {
                Self::check_pair(pair)?;
                Self::check_amount(volume)?;
                Self::check_amount(price)?;
                Ok(vec![
                    "paper".to_owned(),
                    "sell".to_owned(),
                    pair.clone(),
                    volume.clone(),
                    "--type".to_owned(),
                    "limit".to_owned(),
                    "--price".to_owned(),
                    price.clone(),
                    "-o".to_owned(),
                    "json".to_owned(),
                ])
            }
            Self::Orders => Ok(vec![
                "paper".to_owned(),
                "orders".to_owned(),
                "-o".to_owned(),
                "json".to_owned(),
            ]),
            Self::Cancel { order_id } => {
                let id = order_id.trim();
                if id.is_empty()
                    || id.len() > 64
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return Err(PaperAdapterError::InvalidInput("order id"));
                }
                Ok(vec![
                    "paper".to_owned(),
                    "cancel".to_owned(),
                    id.to_owned(),
                    "-o".to_owned(),
                    "json".to_owned(),
                ])
            }
            Self::CancelAll => Ok(vec![
                "paper".to_owned(),
                "cancel-all".to_owned(),
                "-o".to_owned(),
                "json".to_owned(),
            ]),
            Self::History => Ok(vec![
                "paper".to_owned(),
                "history".to_owned(),
                "-o".to_owned(),
                "json".to_owned(),
            ]),
            Self::Status => Ok(vec![
                "workspace".to_owned(),
                "status".to_owned(),
                "-o".to_owned(),
                "json".to_owned(),
            ]),
            Self::Balance => Ok(vec![
                "paper".to_owned(),
                "balance".to_owned(),
                "-o".to_owned(),
                "json".to_owned(),
            ]),
        }
    }
}

/// Parse the CLI's stable error envelope from a failed command's stdout.
fn parse_error_envelope(bytes: &[u8]) -> PaperAdapterError {
    let text = String::from_utf8_lossy(bytes);
    match serde_json::from_str::<Value>(text.trim()) {
        Ok(Value::Object(object)) => {
            let category = object
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
            let message = object
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            PaperAdapterError::Api { category, message }
        }
        _ => PaperAdapterError::MalformedResponse,
    }
}

/// Adapter over the official CLI's paper surface.
#[derive(Clone, Debug)]
pub struct KrakenPaperClient {
    config: PaperClientConfig,
}

impl KrakenPaperClient {
    pub fn new(config: PaperClientConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &PaperClientConfig {
        &self.config
    }

    /// Spawn the CLI with an explicit allow-listed environment.
    ///
    /// The child environment is cleared and rebuilt from scratch, so no
    /// `KRAKEN_*` credential variable from the parent can leak in, and no
    /// secret can appear in argv. Paper mode needs no credentials at all.
    fn command(&self, args: &[String]) -> Command {
        let mut command = Command::new(&self.config.program);
        command.args(args);
        command.env_clear();
        command.env("PATH", std::env::var("PATH").unwrap_or_default());
        if let Ok(home) = std::env::var("HOME") {
            command.env("HOME", home);
        }
        // The workspace is selected per command via argv, never inherited.
        command
    }

    /// Run one command and return its parsed JSON object.
    async fn run_json(
        &self,
        command: &PaperCommand,
    ) -> Result<Map<String, Value>, PaperAdapterError> {
        let args = command.to_args()?;
        // Mutating and reading commands both name the workspace explicitly.
        let mut args = args;
        if !matches!(command, PaperCommand::CreateWorkspace { .. }) {
            args.push("--workspace".to_owned());
            args.push(self.config.workspace.clone());
        }

        let mut child = self
            .command(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|error| PaperAdapterError::Process(error.to_string()))?;

        let stdout = child
            .stdout
            .take()
            .ok_or(PaperAdapterError::Process("stdout pipe missing".to_owned()))?;

        // The whole read-and-wait runs under one deadline. A command that does
        // not finish in time is ambiguous: the child is killed and the outcome
        // is never guessed at. The read is bounded, and the size is checked
        // before reaping so a stuck writer cannot wedge the caller.
        let cap = u64::try_from(self.config.max_output_bytes).unwrap_or(u64::MAX);
        let mut bounded = stdout.take(cap + 1);
        let deadline = self.config.timeout;
        let outcome = tokio::time::timeout(deadline, async {
            let mut bytes = Vec::new();
            bounded.read_to_end(&mut bytes).await.map_err(|error| {
                PaperAdapterError::Process(format!("stdout read failed: {error}"))
            })?;
            if bytes.len() > usize::try_from(cap).unwrap_or(usize::MAX) {
                return Err(PaperAdapterError::OutputTooLarge);
            }
            let status = child
                .wait()
                .await
                .map_err(|error| PaperAdapterError::Process(error.to_string()))?;
            Ok::<(Vec<u8>, std::process::ExitStatus), PaperAdapterError>((bytes, status))
        })
        .await;

        let (bytes, status) = match outcome {
            Ok(Ok(pair)) => pair,
            Ok(Err(error)) => return Err(error),
            Err(_) => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err(PaperAdapterError::Timeout);
            }
        };

        // Route on the exit code first; only successful commands must parse.
        match status.code() {
            Some(0) => {}
            Some(1) => return Err(parse_error_envelope(&bytes)),
            Some(2) => {
                let message = parse_error_envelope(&bytes);
                return Err(match message {
                    PaperAdapterError::Api { message, .. } => PaperAdapterError::Usage { message },
                    other => other,
                });
            }
            other => {
                return Err(PaperAdapterError::Process(format!(
                    "kraken CLI exited with status {other:?}"
                )));
            }
        }

        let text = String::from_utf8(bytes).map_err(|_| PaperAdapterError::MalformedResponse)?;
        let parsed: Value =
            serde_json::from_str(text.trim()).map_err(|_| PaperAdapterError::MalformedResponse)?;
        parsed
            .as_object()
            .cloned()
            .ok_or(PaperAdapterError::MalformedResponse)
    }
    /// Enforce the paper-mode marker on every successful response.
    fn require_paper_mode(object: &Map<String, Value>) -> Result<(), PaperAdapterError> {
        match object.get("mode").and_then(Value::as_str) {
            Some(PAPER_MODE) => Ok(()),
            Some(other) => Err(PaperAdapterError::NotPaperMode(other.to_owned())),
            None => Err(PaperAdapterError::NotPaperMode("<missing>".to_owned())),
        }
    }

    /// Verify the target workspace exists, is in paper mode, and is the
    /// workspace this client is configured for. Called before mutations.
    pub async fn verify_workspace(&self) -> Result<WorkspaceStatus, PaperAdapterError> {
        let object = self.run_json(&PaperCommand::Status).await?;
        Self::require_paper_mode(&object)?;
        let status = WorkspaceStatus::from_value(&Value::Object(object))?;
        if status.workspace != self.config.workspace {
            return Err(PaperAdapterError::WorkspaceMismatch(format!(
                "configured {} but CLI is using {}",
                self.config.workspace, status.workspace
            )));
        }
        Ok(status)
    }

    /// Create the configured paper workspace. The CLI reports paper mode.
    pub async fn create_workspace(
        &self,
        capital: &str,
        currency: &str,
        fee_rate: &str,
        slippage_rate: &str,
    ) -> Result<WorkspaceCreateReceipt, PaperAdapterError> {
        let command = PaperCommand::CreateWorkspace {
            name: self.config.workspace.clone(),
            capital: capital.to_owned(),
            currency: currency.to_owned(),
            fee_rate: fee_rate.to_owned(),
            slippage_rate: slippage_rate.to_owned(),
        };
        // Workspace creation targets the new name via argv, after the
        // command's own arguments.
        let object = self.run_json(&command).await?;
        Self::require_paper_mode(&object)?;
        WorkspaceCreateReceipt::from_value(&Value::Object(object))
    }

    /// Place a paper order after verifying the workspace identity.
    pub async fn submit(&self, command: &PaperCommand) -> Result<OrderReceipt, PaperAdapterError> {
        self.verify_workspace().await?;
        let object = self.run_json(command).await?;
        Self::require_paper_mode(&object)?;
        let receipt = OrderReceipt::from_value(&Value::Object(object))?;
        if receipt.workspace != self.config.workspace {
            return Err(PaperAdapterError::WorkspaceMismatch(format!(
                "configured {} but CLI is using {}",
                self.config.workspace, receipt.workspace
            )));
        }
        Ok(receipt)
    }

    /// Paper workspace status, workspace identity enforced.
    pub async fn status(&self) -> Result<WorkspaceStatus, PaperAdapterError> {
        self.verify_workspace().await
    }

    /// Open paper orders.
    pub async fn orders(&self) -> Result<PaperOrders, PaperAdapterError> {
        let object = self.run_json(&PaperCommand::Orders).await?;
        Self::require_paper_mode(&object)?;
        let count = object
            .get("count")
            .and_then(Value::as_u64)
            .ok_or(PaperAdapterError::MalformedResponse)?;
        let orders = object
            .get("open_orders")
            .and_then(Value::as_array)
            .ok_or(PaperAdapterError::MalformedResponse)?
            .iter()
            .map(crate::models::PaperOrder::from_value)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PaperOrders { orders, count })
    }

    /// Filled paper trade history.
    pub async fn history(&self) -> Result<PaperHistory, PaperAdapterError> {
        let object = self.run_json(&PaperCommand::History).await?;
        Self::require_paper_mode(&object)?;
        let filled_count = object
            .get("filled_count")
            .and_then(Value::as_u64)
            .ok_or(PaperAdapterError::MalformedResponse)?;
        let cancelled_count = object
            .get("cancelled_count")
            .and_then(Value::as_u64)
            .ok_or(PaperAdapterError::MalformedResponse)?;
        let trades = object
            .get("trades")
            .and_then(Value::as_array)
            .ok_or(PaperAdapterError::MalformedResponse)?
            .iter()
            .map(PaperTrade::from_value)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PaperHistory {
            trades,
            filled_count,
            cancelled_count,
        })
    }

    /// Paper balances per asset.
    pub async fn balance(&self) -> Result<Vec<PaperBalance>, PaperAdapterError> {
        let object = self.run_json(&PaperCommand::Balance).await?;
        Self::require_paper_mode(&object)?;
        let balances = object
            .get("balances")
            .and_then(Value::as_object)
            .ok_or(PaperAdapterError::MalformedResponse)?;
        let mut result = Vec::with_capacity(balances.len());
        for (asset, value) in balances {
            let entry = value
                .as_object()
                .ok_or(PaperAdapterError::MalformedResponse)?;
            let read = |key: &str| -> Result<trading_domain::Decimal, PaperAdapterError> {
                entry
                    .get(key)
                    .and_then(|value| match value {
                        Value::String(text) => trading_domain::Decimal::from_str(text).ok(),
                        Value::Number(number) => number.as_f64().and_then(|float| {
                            trading_domain::Decimal::from_str(&format!("{float}")).ok()
                        }),
                        _ => None,
                    })
                    .ok_or(PaperAdapterError::InvalidAmount(key.to_owned()))
            };
            result.push(PaperBalance {
                asset: asset.clone(),
                total: read("total")?,
                reserved: read("reserved")?,
                available: read("available")?,
            });
        }
        Ok(result)
    }

    /// Cancel one open order (or all), identity enforced.
    pub async fn cancel(&self, order_id: &str) -> Result<CancelReceipt, PaperAdapterError> {
        self.verify_workspace().await?;
        let object = self
            .run_json(&PaperCommand::Cancel {
                order_id: order_id.to_owned(),
            })
            .await?;
        Self::require_paper_mode(&object)?;
        Ok(CancelReceipt {
            cancelled: object
                .get("cancelled")
                .and_then(Value::as_array)
                .map(|array| {
                    array
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            workspace: self.config.workspace.clone(),
        })
    }

    pub async fn cancel_all(&self) -> Result<CancelReceipt, PaperAdapterError> {
        self.verify_workspace().await?;
        let object = self.run_json(&PaperCommand::CancelAll).await?;
        Self::require_paper_mode(&object)?;
        Ok(CancelReceipt {
            cancelled: object
                .get("cancelled")
                .and_then(Value::as_array)
                .map(|array| {
                    array
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default(),
            workspace: self.config.workspace.clone(),
        })
    }
}
