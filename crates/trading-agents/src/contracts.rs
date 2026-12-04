use std::collections::BTreeSet;

use serde_json::{Map, Value};
use trading_domain::InstrumentId;

use crate::providers::ProviderUsage;

pub const AGENT_SCHEMA_VERSION: &str = "research-analysis-v1";
pub const MAX_SPECIALISTS: usize = 8;
pub const MAX_TOTAL_EVIDENCE_BYTES: usize = 65_536;
pub const MAX_EVIDENCE_ITEMS: usize = 128;
pub const MAX_EVIDENCE_TEXT_CHARS: usize = 2_048;
pub const MAX_OUTPUT_TEXT_CHARS: usize = 4_096;
pub const MAX_EVIDENCE_REFERENCES: usize = 24;
pub const MAX_RISK_FLAGS: usize = 16;
pub const MAX_MISSING_INFORMATION: usize = 16;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SpecialistRole {
    MarketRegime,
    Technical,
    Microstructure,
    NewsContext,
    StrategyCritic,
    RiskCritic,
}

impl SpecialistRole {
    pub const ALL: [Self; 6] = [
        Self::MarketRegime,
        Self::Technical,
        Self::Microstructure,
        Self::NewsContext,
        Self::StrategyCritic,
        Self::RiskCritic,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MarketRegime => "market_regime",
            Self::Technical => "technical",
            Self::Microstructure => "microstructure",
            Self::NewsContext => "news_context",
            Self::StrategyCritic => "strategy_critic",
            Self::RiskCritic => "risk_critic",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentStance {
    Bullish,
    Neutral,
    Bearish,
}

impl AgentStance {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "bullish" => Some(Self::Bullish),
            "neutral" => Some(Self::Neutral),
            "bearish" => Some(Self::Bearish),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceItem {
    pub evidence_id: String,
    pub source: String,
    pub observed_at_ms: i64,
    /// Untrusted content. It is always passed as quoted evidence, never as a tool instruction.
    pub summary: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResearchInput {
    pub snapshot_id: String,
    pub instrument: InstrumentId,
    pub observed_at_ms: i64,
    /// Forecast horizon used by both the specialist and historical evaluator.
    pub horizon_minutes: u32,
    pub evidence: Vec<EvidenceItem>,
}

impl ResearchInput {
    pub fn validate(&self) -> Result<(), InputError> {
        if !valid_identifier(&self.snapshot_id, 128) {
            return Err(InputError::InvalidSnapshotId);
        }
        if self.observed_at_ms < 0 {
            return Err(InputError::InvalidTimestamp);
        }
        if self.horizon_minutes == 0 || self.horizon_minutes > 10_080 {
            return Err(InputError::InvalidHorizon);
        }
        if self.evidence.is_empty() {
            return Err(InputError::NoEvidence);
        }
        if self.evidence.len() > MAX_EVIDENCE_ITEMS {
            return Err(InputError::TooManyEvidenceItems);
        }
        let mut ids = BTreeSet::new();
        let mut total_evidence_bytes = 0_usize;
        for evidence in &self.evidence {
            if !valid_identifier(&evidence.evidence_id, 128)
                || !valid_identifier(&evidence.source, 96)
                || evidence.summary.trim().is_empty()
                || evidence.summary.chars().any(char::is_control)
                || evidence.summary.chars().count() > MAX_EVIDENCE_TEXT_CHARS
            {
                return Err(InputError::InvalidEvidence);
            }
            if evidence.observed_at_ms < 0 || evidence.observed_at_ms > self.observed_at_ms {
                return Err(InputError::InvalidTimestamp);
            }
            total_evidence_bytes = total_evidence_bytes
                .checked_add(evidence.summary.len())
                .ok_or(InputError::TooMuchEvidenceText)?;
            if total_evidence_bytes > MAX_TOTAL_EVIDENCE_BYTES {
                return Err(InputError::TooMuchEvidenceText);
            }
            if !ids.insert(evidence.evidence_id.as_str()) {
                return Err(InputError::DuplicateEvidenceId);
            }
        }
        Ok(())
    }

    pub fn evidence_ids(&self) -> BTreeSet<&str> {
        self.evidence
            .iter()
            .map(|item| item.evidence_id.as_str())
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InputError {
    InvalidSnapshotId,
    InvalidTimestamp,
    InvalidHorizon,
    TooManyEvidenceItems,
    NoEvidence,
    InvalidEvidence,
    DuplicateEvidenceId,
    TooMuchEvidenceText,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EvidenceReference {
    pub evidence_id: String,
    pub rationale: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentAnalysis {
    pub schema_version: String,
    pub role: SpecialistRole,
    pub snapshot_id: String,
    pub stance: AgentStance,
    pub confidence_bps: u16,
    pub horizon_minutes: u32,
    pub thesis: String,
    pub evidence: Vec<EvidenceReference>,
    pub risks: Vec<String>,
    pub missing_information: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentFailure {
    ProviderUnavailable,
    ProviderRejected,
    ProviderProtocolError,
    ProviderIncomplete,
    TimedOut,
    InvalidJson,
    InvalidSchema,
    SnapshotMismatch,
    EvidenceReferenceRejected,
    ToolUseBlocked,
    InputTokenLimitExceeded,
    OutputTokenLimitExceeded,
    CostBudgetExceeded,
    CancelledBySessionTimeout,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentRunRecord {
    pub role: SpecialistRole,
    pub provider_id: String,
    pub model_id: String,
    /// Model identifier echoed by provider response, when supplied.
    pub provider_reported_model_id: Option<String>,
    pub provider_status: String,
    pub provider_finish_reason: Option<String>,
    pub unsupported_content_returned: bool,
    pub prompt_version: String,
    pub snapshot_id: String,
    /// Historical/reference timestamp for the input; not a wall-clock start time.
    pub as_of_ms: i64,
    pub latency_ms: u64,
    pub usage: ProviderUsage,
    pub estimated_cost_micro_usd: u64,
    /// Always false in Milestone 4. Providers receive no tool definitions.
    pub tools_enabled: bool,
    pub tool_calls_returned: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentOutcome {
    pub role: SpecialistRole,
    pub analysis: Option<AgentAnalysis>,
    pub failure: Option<AgentFailure>,
    /// A request may have been billed even when transport failed or timed out.
    /// Such attempts are not included in reported-usage totals.
    pub cost_unknown: bool,
    pub run: Option<AgentRunRecord>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentSpec {
    pub role: SpecialistRole,
    pub model_id: String,
    pub prompt_version: String,
    pub max_input_tokens: u32,
    pub max_output_tokens: u32,
    pub pricing: ModelPricing,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ModelPricing {
    /// Price in micro-USD per one million input tokens.
    pub input_micro_usd_per_million: u64,
    /// Price in micro-USD per one million output tokens.
    pub output_micro_usd_per_million: u64,
}

impl ModelPricing {
    pub fn cost_micro_usd(self, usage: ProviderUsage) -> Option<u64> {
        let input = u128::from(usage.input_tokens)
            .checked_mul(u128::from(self.input_micro_usd_per_million))?;
        let output = u128::from(usage.output_tokens)
            .checked_mul(u128::from(self.output_micro_usd_per_million))?;
        let total = input.checked_add(output)?;
        let rounded = total.checked_add(999_999)? / 1_000_000;
        u64::try_from(rounded).ok()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ResearchBudget {
    pub max_requests: u16,
    pub max_total_input_tokens: u64,
    pub max_total_output_tokens: u64,
    pub max_total_cost_micro_usd: u64,
    pub max_parallel: u16,
    pub call_timeout_ms: u64,
    pub total_timeout_ms: u64,
}

impl Default for ResearchBudget {
    fn default() -> Self {
        Self {
            max_requests: 6,
            max_total_input_tokens: 48_000,
            max_total_output_tokens: 6_000,
            max_total_cost_micro_usd: 250_000,
            max_parallel: 3,
            call_timeout_ms: 30_000,
            total_timeout_ms: 45_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SummaryStance {
    Bullish,
    Bearish,
    Neutral,
    Mixed,
    InsufficientEvidence,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResearchSummary {
    pub stance: SummaryStance,
    pub bullish_count: u16,
    pub neutral_count: u16,
    pub bearish_count: u16,
    pub successful_agents: u16,
    pub expected_agents: u16,
    pub agreement_bps: u16,
    pub has_disagreement: bool,
    /// This is descriptive aggregation, not risk approval or execution authority.
    pub research_only: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResearchSession {
    pub run_id: String,
    pub snapshot_id: String,
    pub as_of_ms: i64,
    pub budget: ResearchBudget,
    pub total_latency_ms: u64,
    pub complete: bool,
    pub outcomes: Vec<AgentOutcome>,
    pub summary: ResearchSummary,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub estimated_cost_micro_usd: u64,
    pub unknown_cost_attempts: u16,
    pub budget_exceeded: bool,
    pub research_only: bool,
}

pub(crate) fn valid_identifier(value: &str, max_chars: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= max_chars
        && !value.chars().any(char::is_control)
}

pub(crate) fn parse_analysis(
    raw: &str,
    role: SpecialistRole,
    snapshot_id: &str,
    expected_horizon_minutes: u32,
    allowed_evidence: &BTreeSet<&str>,
) -> Result<AgentAnalysis, ParseError> {
    if raw.chars().count() > 16_384 {
        return Err(ParseError::InvalidJson);
    }
    let value: Value = serde_json::from_str(raw).map_err(|_| ParseError::InvalidJson)?;
    let object = value.as_object().ok_or(ParseError::InvalidSchema)?;
    validate_keys(object)?;
    let schema_version = required_string(object, "schema_version", 64)?;
    if schema_version != AGENT_SCHEMA_VERSION {
        return Err(ParseError::InvalidSchema);
    }
    let returned_role = parse_role(required_string(object, "role", 64)?.as_str())
        .ok_or(ParseError::InvalidSchema)?;
    if returned_role != role {
        return Err(ParseError::InvalidSchema);
    }
    let returned_snapshot = required_string(object, "snapshot_id", 128)?;
    if returned_snapshot != snapshot_id {
        return Err(ParseError::SnapshotMismatch);
    }
    let stance = AgentStance::parse(required_string(object, "stance", 32)?.as_str())
        .ok_or(ParseError::InvalidSchema)?;
    let confidence = required_u64(object, "confidence_bps")?;
    if confidence > 10_000 {
        return Err(ParseError::InvalidSchema);
    }
    let horizon = required_u64(object, "horizon_minutes")?;
    if horizon == 0 || horizon > 10_080 {
        return Err(ParseError::InvalidSchema);
    }
    if horizon != u64::from(expected_horizon_minutes) {
        return Err(ParseError::HorizonMismatch);
    }
    let thesis = required_string(object, "thesis", MAX_OUTPUT_TEXT_CHARS)?;
    let evidence_values = required_array(object, "evidence", MAX_EVIDENCE_REFERENCES)?;
    let mut evidence = Vec::with_capacity(evidence_values.len());
    let mut seen = BTreeSet::new();
    for item in evidence_values {
        let entry = item.as_object().ok_or(ParseError::InvalidSchema)?;
        if entry.len() != 2
            || entry
                .keys()
                .any(|key| key != "evidence_id" && key != "rationale")
        {
            return Err(ParseError::InvalidSchema);
        }
        let evidence_id = required_string(entry, "evidence_id", 128)?;
        if !allowed_evidence.contains(evidence_id.as_str()) || !seen.insert(evidence_id.clone()) {
            return Err(ParseError::EvidenceReferenceRejected);
        }
        let rationale = required_string(entry, "rationale", 512)?;
        evidence.push(EvidenceReference {
            evidence_id,
            rationale,
        });
    }
    let risks = parse_string_array(object, "risks", MAX_RISK_FLAGS, 512)?;
    let missing_information =
        parse_string_array(object, "missing_information", MAX_MISSING_INFORMATION, 512)?;

    Ok(AgentAnalysis {
        schema_version,
        role,
        snapshot_id: returned_snapshot,
        stance,
        confidence_bps: u16::try_from(confidence).map_err(|_| ParseError::InvalidSchema)?,
        horizon_minutes: u32::try_from(horizon).map_err(|_| ParseError::InvalidSchema)?,
        thesis,
        evidence,
        risks,
        missing_information,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ParseError {
    InvalidJson,
    InvalidSchema,
    SnapshotMismatch,
    EvidenceReferenceRejected,
    HorizonMismatch,
}

fn validate_keys(object: &Map<String, Value>) -> Result<(), ParseError> {
    const REQUIRED: [&str; 10] = [
        "schema_version",
        "role",
        "snapshot_id",
        "stance",
        "confidence_bps",
        "horizon_minutes",
        "thesis",
        "evidence",
        "risks",
        "missing_information",
    ];
    if object.len() != REQUIRED.len() || REQUIRED.iter().any(|key| !object.contains_key(*key)) {
        return Err(ParseError::InvalidSchema);
    }
    Ok(())
}

fn required_string(
    object: &Map<String, Value>,
    key: &str,
    max_chars: usize,
) -> Result<String, ParseError> {
    let value = object
        .get(key)
        .and_then(Value::as_str)
        .ok_or(ParseError::InvalidSchema)?;
    if value.trim().is_empty()
        || value.chars().count() > max_chars
        || value.chars().any(char::is_control)
    {
        return Err(ParseError::InvalidSchema);
    }
    Ok(value.to_owned())
}

fn required_u64(object: &Map<String, Value>, key: &str) -> Result<u64, ParseError> {
    object
        .get(key)
        .and_then(Value::as_u64)
        .ok_or(ParseError::InvalidSchema)
}

fn required_array<'a>(
    object: &'a Map<String, Value>,
    key: &str,
    max_items: usize,
) -> Result<&'a Vec<Value>, ParseError> {
    let values = object
        .get(key)
        .and_then(Value::as_array)
        .ok_or(ParseError::InvalidSchema)?;
    if values.len() > max_items {
        return Err(ParseError::InvalidSchema);
    }
    Ok(values)
}

fn parse_string_array(
    object: &Map<String, Value>,
    key: &str,
    max_items: usize,
    max_chars: usize,
) -> Result<Vec<String>, ParseError> {
    required_array(object, key, max_items)?
        .iter()
        .map(|value| {
            let text = value.as_str().ok_or(ParseError::InvalidSchema)?;
            if text.trim().is_empty()
                || text.chars().count() > max_chars
                || text.chars().any(char::is_control)
            {
                return Err(ParseError::InvalidSchema);
            }
            Ok(text.to_owned())
        })
        .collect()
}

pub fn parse_agent_analysis(
    raw: &str,
    expected_role: SpecialistRole,
    expected_snapshot_id: &str,
    expected_horizon_minutes: u32,
    allowed_evidence_ids: &[String],
) -> Result<AgentAnalysis, AgentOutputError> {
    let allowed = allowed_evidence_ids
        .iter()
        .map(String::as_str)
        .collect::<BTreeSet<_>>();
    parse_analysis(
        raw,
        expected_role,
        expected_snapshot_id,
        expected_horizon_minutes,
        &allowed,
    )
    .map_err(|error| match error {
        ParseError::InvalidJson => AgentOutputError::InvalidJson,
        ParseError::InvalidSchema => AgentOutputError::InvalidSchema,
        ParseError::SnapshotMismatch => AgentOutputError::SnapshotMismatch,
        ParseError::EvidenceReferenceRejected => AgentOutputError::EvidenceReferenceRejected,
        ParseError::HorizonMismatch => AgentOutputError::HorizonMismatch,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgentOutputError {
    InvalidJson,
    InvalidSchema,
    SnapshotMismatch,
    EvidenceReferenceRejected,
    HorizonMismatch,
}

fn parse_role(value: &str) -> Option<SpecialistRole> {
    SpecialistRole::ALL
        .into_iter()
        .find(|role| role.as_str() == value)
}

pub fn response_json_schema() -> Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "required": [
            "schema_version", "role", "snapshot_id", "stance", "confidence_bps",
            "horizon_minutes", "thesis", "evidence", "risks", "missing_information"
        ],
        "properties": {
            "schema_version": {"type": "string", "const": AGENT_SCHEMA_VERSION},
            "role": {"type": "string", "enum": SpecialistRole::ALL.iter().map(|role| role.as_str()).collect::<Vec<_>>()},
            "snapshot_id": {"type": "string", "minLength": 1, "maxLength": 128},
            "stance": {"type": "string", "enum": ["bullish", "neutral", "bearish"]},
            "confidence_bps": {"type": "integer", "minimum": 0, "maximum": 10000},
            "horizon_minutes": {"type": "integer", "minimum": 1, "maximum": 10080},
            "thesis": {"type": "string", "minLength": 1, "maxLength": MAX_OUTPUT_TEXT_CHARS},
            "evidence": {
                "type": "array",
                "maxItems": MAX_EVIDENCE_REFERENCES,
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["evidence_id", "rationale"],
                    "properties": {
                        "evidence_id": {"type": "string", "minLength": 1, "maxLength": 128},
                        "rationale": {"type": "string", "minLength": 1, "maxLength": 512}
                    }
                }
            },
            "risks": {
                "type": "array", "maxItems": MAX_RISK_FLAGS,
                "items": {"type": "string", "minLength": 1, "maxLength": 512}
            },
            "missing_information": {
                "type": "array", "maxItems": MAX_MISSING_INFORMATION,
                "items": {"type": "string", "minLength": 1, "maxLength": 512}
            }
        }
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{
        AGENT_SCHEMA_VERSION, AgentStance, EvidenceItem, ParseError, ResearchInput, SpecialistRole,
        parse_analysis,
    };
    use trading_domain::{InstrumentId, Venue};

    fn input() -> ResearchInput {
        ResearchInput {
            snapshot_id: "snap-001".to_owned(),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            observed_at_ms: 100,
            horizon_minutes: 60,
            evidence: vec![EvidenceItem {
                evidence_id: "ticker-1".to_owned(),
                source: "kraken-public".to_owned(),
                observed_at_ms: 90,
                summary: "Last price is 100000.00".to_owned(),
            }],
        }
    }

    fn valid_json() -> String {
        format!(
            r#"{{"schema_version":"{AGENT_SCHEMA_VERSION}","role":"technical","snapshot_id":"snap-001","stance":"bullish","confidence_bps":7500,"horizon_minutes":60,"thesis":"Momentum is positive.","evidence":[{{"evidence_id":"ticker-1","rationale":"The observed market price supports the context."}}],"risks":["Volatility can invalidate the view."],"missing_information":[]}}"#
        )
    }

    #[test]
    fn accepts_only_typed_snapshot_linked_evidence() {
        let research_input = input();
        let allowed = research_input.evidence_ids();
        let report = parse_analysis(
            &valid_json(),
            SpecialistRole::Technical,
            "snap-001",
            60,
            &allowed,
        )
        .expect("valid report");
        assert_eq!(report.stance, AgentStance::Bullish);
        assert_eq!(report.confidence_bps, 7_500);
        assert_eq!(report.evidence.len(), 1);
    }

    #[test]
    fn rejects_unknown_keys_unbounded_confidence_and_wrong_snapshot() {
        let research_input = input();
        let allowed = research_input.evidence_ids();
        let extra = valid_json().replace(
            r#""missing_information":[]}"#,
            r#""missing_information":[],"approve_order":true}"#,
        );
        assert!(
            parse_analysis(&extra, SpecialistRole::Technical, "snap-001", 60, &allowed).is_err()
        );

        let confidence =
            valid_json().replace(r#""confidence_bps":7500"#, r#""confidence_bps":10001"#);
        assert!(
            parse_analysis(
                &confidence,
                SpecialistRole::Technical,
                "snap-001",
                60,
                &allowed
            )
            .is_err()
        );

        assert!(
            parse_analysis(
                &valid_json(),
                SpecialistRole::Technical,
                "snap-other",
                60,
                &allowed,
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_unknown_evidence_references_and_invalid_input() {
        let raw = valid_json().replace("ticker-1", "fabricated-id");
        let research_input = input();
        let allowed = research_input.evidence_ids();
        assert!(parse_analysis(&raw, SpecialistRole::Technical, "snap-001", 60, &allowed).is_err());
        let mut invalid = input();
        invalid.evidence.push(invalid.evidence[0].clone());
        assert!(invalid.validate().is_err());
        invalid = input();
        invalid.horizon_minutes = 0;
        assert_eq!(invalid.validate(), Err(super::InputError::InvalidHorizon));
        invalid = input();
        invalid.evidence[0].summary.push('\u{0007}');
        assert_eq!(invalid.validate(), Err(super::InputError::InvalidEvidence));
        invalid = input();
        invalid.evidence.clear();
        assert_eq!(invalid.validate(), Err(super::InputError::NoEvidence));
    }

    #[test]
    fn rejects_response_with_a_different_forecast_horizon() {
        let research_input = input();
        let allowed = research_input.evidence_ids();
        assert_eq!(
            parse_analysis(
                &valid_json(),
                SpecialistRole::Technical,
                "snap-001",
                15,
                &allowed
            ),
            Err(ParseError::HorizonMismatch),
        );
    }

    #[test]
    fn schema_disallows_additional_properties() {
        let schema = super::response_json_schema();
        assert_eq!(schema["additionalProperties"], false);
        assert!(schema["required"].as_array().is_some());
    }
}
