/// Append-only audit record.
///
/// Audit events are never mutated or deleted after creation. Every future
/// state change that affects configuration, risk decisions, order intents,
/// fills, or data quality must be reconstructible from these records.
/// Summaries must never contain credentials, secrets, or sensitive account
/// data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditEvent {
    event_id: String,
    occurred_at_ms: i64,
    actor: AuditActor,
    category: AuditCategory,
    summary: String,
    correlation_id: String,
}

/// Who or what produced the event. AI agents are research actors only; they
/// can never be the actor that approves or executes an order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditActor {
    Operator,
    RiskEngine,
    MarketAdapter,
    ResearchAgent,
    PaperExecutor,
    System,
}

/// Coarse event classification used for filtering and retention.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditCategory {
    Configuration,
    RiskDecision,
    OrderIntent,
    OrderEvent,
    Fill,
    DataQuality,
    Security,
    System,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditEventError {
    InvalidEventId,
    InvalidTimestamp,
    EmptySummary,
    SummaryTooLong,
    InvalidCorrelationId,
}

impl AuditEvent {
    pub const MAX_SUMMARY_LEN: usize = 256;

    /// Builds a validated audit event. Fails closed on empty identifiers,
    /// unrepresentable timestamps, and empty or oversized summaries.
    pub fn try_new(
        event_id: impl Into<String>,
        occurred_at_ms: i64,
        actor: AuditActor,
        category: AuditCategory,
        summary: impl Into<String>,
        correlation_id: impl Into<String>,
    ) -> Result<Self, AuditEventError> {
        let event_id = event_id.into();
        if event_id.trim().is_empty() || event_id.len() > 128 {
            return Err(AuditEventError::InvalidEventId);
        }

        if occurred_at_ms < 0 {
            return Err(AuditEventError::InvalidTimestamp);
        }

        let summary = summary.into();
        let trimmed = summary.trim();
        if trimmed.is_empty() {
            return Err(AuditEventError::EmptySummary);
        }
        if summary.len() > Self::MAX_SUMMARY_LEN {
            return Err(AuditEventError::SummaryTooLong);
        }

        let correlation_id = correlation_id.into();
        if correlation_id.trim().is_empty() || correlation_id.len() > 128 {
            return Err(AuditEventError::InvalidCorrelationId);
        }

        Ok(Self {
            event_id,
            occurred_at_ms,
            actor,
            category,
            summary,
            correlation_id,
        })
    }

    pub fn event_id(&self) -> &str {
        &self.event_id
    }

    pub const fn occurred_at_ms(&self) -> i64 {
        self.occurred_at_ms
    }

    pub const fn actor(&self) -> AuditActor {
        self.actor
    }

    pub const fn category(&self) -> AuditCategory {
        self.category
    }

    pub fn summary(&self) -> &str {
        &self.summary
    }

    pub fn correlation_id(&self) -> &str {
        &self.correlation_id
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{AuditActor, AuditCategory, AuditEvent, AuditEventError};

    #[test]
    fn records_a_valid_audit_event() {
        let event = AuditEvent::try_new(
            "event-1",
            10,
            AuditActor::RiskEngine,
            AuditCategory::RiskDecision,
            "candidate rejected: daily loss limit",
            "candidate-1",
        )
        .expect("valid event");

        assert_eq!(event.event_id(), "event-1");
        assert_eq!(event.occurred_at_ms(), 10);
        assert_eq!(event.actor(), AuditActor::RiskEngine);
        assert_eq!(event.category(), AuditCategory::RiskDecision);
        assert_eq!(event.correlation_id(), "candidate-1");
    }

    #[test]
    fn rejects_empty_summary() {
        let result = AuditEvent::try_new(
            "event-2",
            10,
            AuditActor::System,
            AuditCategory::System,
            "   ",
            "correlation-1",
        );
        assert_eq!(result.err(), Some(AuditEventError::EmptySummary));
    }

    #[test]
    fn rejects_oversized_summary() {
        let summary = "x".repeat(AuditEvent::MAX_SUMMARY_LEN + 1);
        let result = AuditEvent::try_new(
            "event-3",
            10,
            AuditActor::System,
            AuditCategory::System,
            summary,
            "correlation-1",
        );
        assert_eq!(result.err(), Some(AuditEventError::SummaryTooLong));
    }

    #[test]
    fn rejects_negative_timestamp() {
        let result = AuditEvent::try_new(
            "event-4",
            -1,
            AuditActor::Operator,
            AuditCategory::Configuration,
            "mode change",
            "correlation-1",
        );
        assert_eq!(result.err(), Some(AuditEventError::InvalidTimestamp));
    }

    #[test]
    fn rejects_empty_correlation_id() {
        let result = AuditEvent::try_new(
            "event-5",
            10,
            AuditActor::PaperExecutor,
            AuditCategory::Fill,
            "fill recorded",
            " ",
        );
        assert_eq!(result.err(), Some(AuditEventError::InvalidCorrelationId));
    }
}
