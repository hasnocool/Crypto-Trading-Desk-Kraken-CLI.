use serde_json::Error as JsonError;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::{LedgerError, PaperEvent, PaperLedger};

pub const MAX_JOURNAL_BYTES: usize = 64 * 1024 * 1024;

/// Process-global registry of per-path gates so two stores for the same
/// journal file in one process serialize against each other.
fn gate_for(path: &Path) -> Arc<Mutex<()>> {
    static REGISTRY: OnceLock<std::sync::Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>>> =
        OnceLock::new();
    let registry = REGISTRY.get_or_init(|| std::sync::Mutex::new(BTreeMap::new()));
    let mut guard = registry
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.entry(path.to_path_buf()).or_default().clone()
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum JournalError {
    Io(String),
    InvalidUtf8,
    TooLarge,
    InvalidRecord,
    Ledger(LedgerError),
}

impl From<LedgerError> for JournalError {
    fn from(value: LedgerError) -> Self {
        Self::Ledger(value)
    }
}

impl std::fmt::Display for JournalError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for JournalError {}

/// Async JSONL journal. Clones share a process-local async mutex. Saving writes a
/// complete replacement file, syncs it, then atomically renames it over the old log.
#[derive(Clone)]
pub struct PaperJournalStore {
    path: PathBuf,
    gate: Arc<Mutex<()>>,
}

impl PaperJournalStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let gate = gate_for(&path);
        Self { path, gate }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn load(&self) -> Result<Option<PaperLedger>, JournalError> {
        let _guard = self.gate.lock().await;
        let file = match tokio::fs::File::open(&self.path).await {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(JournalError::Io(error.to_string())),
        };
        let mut bytes = Vec::with_capacity(64 * 1024);
        let mut bounded = file.take(u64::try_from(MAX_JOURNAL_BYTES).unwrap_or(67_108_864) + 1);
        bounded
            .read_to_end(&mut bytes)
            .await
            .map_err(|error| JournalError::Io(error.to_string()))?;
        if bytes.len() > MAX_JOURNAL_BYTES {
            return Err(JournalError::TooLarge);
        }
        // Parsing up to 64 MiB of JSONL is CPU work: run it on a blocking
        // thread instead of the async executor.
        let events = tokio::task::spawn_blocking(move || {
            let text = std::str::from_utf8(&bytes).map_err(|_| JournalError::InvalidUtf8)?;
            if text.trim().is_empty() {
                return Err(JournalError::InvalidRecord);
            }
            let mut events = Vec::new();
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                let event = serde_json::from_str::<PaperEvent>(line)
                    .map_err(|_| JournalError::InvalidRecord)?;
                events.push(event);
            }
            Ok::<Vec<PaperEvent>, JournalError>(events)
        })
        .await
        .map_err(|_| JournalError::InvalidRecord)??;
        Ok(Some(PaperLedger::restore(events)?))
    }

    pub async fn save(&self, ledger: &PaperLedger) -> Result<(), JournalError> {
        let _guard = self.gate.lock().await;
        // Serializing the full journal is CPU work: run it on a blocking
        // thread instead of the async executor.
        let events = ledger.events().to_vec();
        let bytes = tokio::task::spawn_blocking(move || {
            let mut bytes = Vec::with_capacity(events.len().saturating_mul(256));
            for event in &events {
                serde_json::to_writer(&mut bytes, event)
                    .map_err(|_: JsonError| JournalError::InvalidRecord)?;
                bytes.push(b'\n');
                if bytes.len() > MAX_JOURNAL_BYTES {
                    return Err(JournalError::TooLarge);
                }
            }
            Ok::<Vec<u8>, JournalError>(bytes)
        })
        .await
        .map_err(|_| JournalError::InvalidRecord)??;
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty());
        if let Some(parent) = parent {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|error| JournalError::Io(error.to_string()))?;
        }
        let file_name = self
            .path
            .file_name()
            .ok_or(JournalError::InvalidRecord)?
            .to_string_lossy()
            .into_owned();
        let temp_path = self.path.with_file_name(format!("{file_name}.tmp"));
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&temp_path)
            .await
            .map_err(|error| JournalError::Io(error.to_string()))?;
        file.write_all(&bytes)
            .await
            .map_err(|error| JournalError::Io(error.to_string()))?;
        file.flush()
            .await
            .map_err(|error| JournalError::Io(error.to_string()))?;
        file.sync_all()
            .await
            .map_err(|error| JournalError::Io(error.to_string()))?;
        drop(file);
        tokio::fs::rename(&temp_path, &self.path)
            .await
            .map_err(|error| JournalError::Io(error.to_string()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::PaperJournalStore;
    use crate::PaperLedger;
    use std::str::FromStr;
    use trading_domain::Decimal;

    #[tokio::test]
    async fn journal_round_trips_and_loads_after_a_new_store_instance() {
        let unique = format!("trading-paper-journal-{}.jsonl", std::process::id());
        let path = std::env::temp_dir().join(unique);
        let store = PaperJournalStore::new(path.clone());
        let cash = Decimal::from_str("10000").expect("cash");
        let ledger = PaperLedger::new(cash, 1).expect("ledger");
        store.save(&ledger).await.expect("save");
        let reopened = PaperJournalStore::new(path.clone());
        let recovered = reopened.load().await.expect("load").expect("session");
        assert_eq!(recovered.cash(), cash);
        assert_eq!(recovered.events(), ledger.events());
        tokio::fs::remove_file(path).await.expect("cleanup");
    }
}
