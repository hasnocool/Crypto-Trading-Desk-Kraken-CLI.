use crate::{Decimal, InstrumentId};

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CandidateId(String);

impl CandidateId {
    pub fn new(value: impl Into<String>) -> Result<Self, CandidateError> {
        let value = value.into();
        if value.trim().is_empty() || value.len() > 128 {
            return Err(CandidateError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StrategyId(String);

impl StrategyId {
    pub fn new(value: impl Into<String>) -> Result<Self, CandidateError> {
        let value = value.into();
        if value.trim().is_empty() || value.len() > 128 {
            return Err(CandidateError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The first release only supports long spot candidates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateSide {
    Long,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiskDecisionKind {
    Approved,
    Rejected,
    Deferred,
}

/// Deterministic risk result. Approval is not created by an AI agent.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RiskDecision {
    pub candidate_id: CandidateId,
    pub kind: RiskDecisionKind,
    pub reasons: Vec<String>,
}

impl RiskDecision {
    pub fn is_approved_for(&self, candidate_id: &CandidateId) -> bool {
        self.kind == RiskDecisionKind::Approved && &self.candidate_id == candidate_id
    }
}

/// Research proposal. This type is not an exchange order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TradeCandidate {
    pub candidate_id: CandidateId,
    pub instrument: InstrumentId,
    pub strategy_id: StrategyId,
    pub strategy_version: String,
    pub snapshot_id: String,
    pub created_at_ms: i64,
    pub expires_at_ms: i64,
    pub side: CandidateSide,
    pub entry: Decimal,
    pub stop: Decimal,
    pub target: Decimal,
    pub thesis: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CandidateError {
    InvalidIdentifier,
    InvalidVersion,
    InvalidSnapshotId,
    InvalidTimestamp,
    InvalidPriceGeometry,
}

impl TradeCandidate {
    pub fn validate(&self) -> Result<(), CandidateError> {
        if self.strategy_version.trim().is_empty() {
            return Err(CandidateError::InvalidVersion);
        }
        if self.snapshot_id.trim().is_empty() {
            return Err(CandidateError::InvalidSnapshotId);
        }
        if self.created_at_ms < 0 || self.expires_at_ms <= self.created_at_ms {
            return Err(CandidateError::InvalidTimestamp);
        }

        let stop_below_entry = self
            .stop
            .checked_cmp(self.entry)
            .is_some_and(|value| value.is_lt());
        let target_above_entry = self
            .target
            .checked_cmp(self.entry)
            .is_some_and(|value| value.is_gt());

        if !self.entry.is_positive() || !stop_below_entry || !target_above_entry {
            return Err(CandidateError::InvalidPriceGeometry);
        }
        Ok(())
    }
}
