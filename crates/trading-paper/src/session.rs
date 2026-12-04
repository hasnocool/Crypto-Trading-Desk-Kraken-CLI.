use trading_domain::{Decimal, MarketSnapshot, TradeCandidate};

use crate::{
    JournalError, MarketProcessingResult, PaperBroker, PaperConfig, PaperError, PaperJournalStore,
    PaperLedger, PaperOrder, SubmitOutcome,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PaperSessionError {
    AlreadyExists,
    NotFound,
    PersistenceFailed,
    Paper(PaperError),
    Journal(JournalError),
}

impl From<PaperError> for PaperSessionError {
    fn from(value: PaperError) -> Self {
        Self::Paper(value)
    }
}

impl From<JournalError> for PaperSessionError {
    fn from(value: JournalError) -> Self {
        Self::Journal(value)
    }
}

impl std::fmt::Display for PaperSessionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for PaperSessionError {}

/// Async application boundary that persists every broker transition before
/// reporting success. Once persistence fails, all later mutations are blocked.
pub struct PaperSession {
    broker: PaperBroker,
    store: PaperJournalStore,
    persistence_failed: bool,
}

impl PaperSession {
    pub async fn create(
        config: PaperConfig,
        store: PaperJournalStore,
        starting_cash: Decimal,
        now_ms: i64,
    ) -> Result<Self, PaperSessionError> {
        if store.load().await?.is_some() {
            return Err(PaperSessionError::AlreadyExists);
        }
        let ledger = PaperLedger::new(starting_cash, now_ms)
            .map_err(|error| PaperSessionError::Paper(PaperError::Ledger(error)))?;
        let broker = PaperBroker::new(config, ledger).map_err(PaperSessionError::Paper)?;
        store.save(broker.ledger()).await?;
        Ok(Self {
            broker,
            store,
            persistence_failed: false,
        })
    }

    pub async fn open(
        config: PaperConfig,
        store: PaperJournalStore,
    ) -> Result<Self, PaperSessionError> {
        let ledger = store.load().await?.ok_or(PaperSessionError::NotFound)?;
        let broker = PaperBroker::new(config, ledger).map_err(PaperSessionError::Paper)?;
        Ok(Self {
            broker,
            store,
            persistence_failed: false,
        })
    }

    pub fn ledger(&self) -> &PaperLedger {
        self.broker.ledger()
    }
    pub const fn config(&self) -> PaperConfig {
        self.broker.config()
    }
    pub const fn persistence_failed(&self) -> bool {
        self.persistence_failed
    }

    fn ensure_writable(&self) -> Result<(), PaperSessionError> {
        if self.persistence_failed {
            Err(PaperSessionError::PersistenceFailed)
        } else {
            Ok(())
        }
    }

    async fn persist_after<T>(
        &mut self,
        result: Result<T, PaperError>,
    ) -> Result<T, PaperSessionError> {
        // Durable state advances only after a successful operation: a failed
        // call must not persist a partially applied mutation.
        match result {
            Ok(value) => match self.store.save(self.broker.ledger()).await {
                Ok(()) => Ok(value),
                Err(error) => {
                    self.persistence_failed = true;
                    Err(PaperSessionError::Journal(error))
                }
            },
            Err(error) => Err(PaperSessionError::Paper(error)),
        }
    }

    pub async fn submit_candidate(
        &mut self,
        candidate: &TradeCandidate,
        snapshot: &MarketSnapshot,
        now_ms: i64,
    ) -> Result<SubmitOutcome, PaperSessionError> {
        self.ensure_writable()?;
        let result = self.broker.submit_candidate(candidate, snapshot, now_ms);
        self.persist_after(result).await
    }

    pub async fn process_market(
        &mut self,
        snapshot: &MarketSnapshot,
        available_base_quantity: Decimal,
        now_ms: i64,
    ) -> Result<MarketProcessingResult, PaperSessionError> {
        self.ensure_writable()?;
        let result = self
            .broker
            .process_market(snapshot, available_base_quantity, now_ms);
        self.persist_after(result).await
    }

    pub async fn close_position(
        &mut self,
        candidate_id: &str,
        now_ms: i64,
    ) -> Result<PaperOrder, PaperSessionError> {
        self.ensure_writable()?;
        let result = self.broker.close_position(candidate_id, now_ms);
        self.persist_after(result).await
    }

    pub async fn pause(&mut self, reason: &str, now_ms: i64) -> Result<(), PaperSessionError> {
        self.ensure_writable()?;
        let result = self.broker.pause(reason, now_ms);
        self.persist_after(result).await
    }

    pub async fn resume(&mut self, now_ms: i64) -> Result<(), PaperSessionError> {
        self.ensure_writable()?;
        let result = self.broker.resume(now_ms);
        self.persist_after(result).await
    }

    pub async fn kill(&mut self, reason: &str, now_ms: i64) -> Result<(), PaperSessionError> {
        self.ensure_writable()?;
        let result = self.broker.kill(reason, now_ms);
        self.persist_after(result).await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{PaperSession, PaperSessionError};
    use crate::{PaperConfig, PaperJournalStore};
    use std::str::FromStr;
    use trading_domain::Decimal;

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("valid decimal fixture")
    }

    #[tokio::test]
    async fn session_persists_kill_and_recovers_latched_state() {
        let path = std::env::temp_dir().join(format!("paper-session-{}.jsonl", std::process::id()));
        let store = PaperJournalStore::new(path.clone());
        let mut session = PaperSession::create(PaperConfig::default(), store, d("10000"), 1)
            .await
            .expect("create");
        session.kill("unit test", 2).await.expect("kill");
        assert!(session.ledger().is_killed());

        let reopened =
            PaperSession::open(PaperConfig::default(), PaperJournalStore::new(path.clone()))
                .await
                .expect("open");
        assert!(reopened.ledger().is_killed());
        assert!(matches!(
            PaperSession::create(
                PaperConfig::default(),
                PaperJournalStore::new(&path),
                d("10000"),
                3,
            )
            .await,
            Err(PaperSessionError::AlreadyExists)
        ));
        tokio::fs::remove_file(path).await.expect("cleanup");
    }
}
