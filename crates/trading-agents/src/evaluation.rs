use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::json;
use sha2::{Digest, Sha256};

use crate::contracts::{
    AgentSpec, AgentStance, ResearchInput, ResearchSession, SpecialistRole, valid_identifier,
};
use crate::coordinator::{CoordinatorError, ResearchCoordinator};
use crate::providers::{ModelProvider, ProviderUsage};

pub const MAX_FROZEN_RESEARCH_CASES: usize = 1_000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LabeledResearchCase {
    /// Only this input is passed to a specialist. The realized label is never
    /// included in the provider prompt or request.
    pub input: ResearchInput,
    /// Forward return measured after input.observed_at_ms over input.horizon_minutes.
    pub forward_return_bps: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrozenResearchManifest {
    pub dataset_id: String,
    pub schema_version: String,
    pub case_count: usize,
    pub first_snapshot_id: String,
    pub last_snapshot_id: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub sha256: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrozenResearchSet {
    manifest: FrozenResearchManifest,
    cases: Vec<LabeledResearchCase>,
}

impl FrozenResearchSet {
    pub fn freeze(
        dataset_id: impl Into<String>,
        cases: Vec<LabeledResearchCase>,
    ) -> Result<Self, EvaluationError> {
        let dataset_id = dataset_id.into();
        if !valid_identifier(&dataset_id, 48)
            || cases.is_empty()
            || cases.len() > MAX_FROZEN_RESEARCH_CASES
        {
            return Err(EvaluationError::InvalidDataset);
        }
        let mut snapshot_ids = BTreeSet::new();
        let mut previous_time = None;
        for case in &cases {
            case.input
                .validate()
                .map_err(|_| EvaluationError::InvalidDataset)?;
            if !snapshot_ids.insert(case.input.snapshot_id.as_str()) {
                return Err(EvaluationError::InvalidDataset);
            }
            if previous_time.is_some_and(|time| case.input.observed_at_ms <= time) {
                return Err(EvaluationError::InvalidDataset);
            }
            previous_time = Some(case.input.observed_at_ms);
        }

        let first = cases.first().ok_or(EvaluationError::InvalidDataset)?;
        let last = cases.last().ok_or(EvaluationError::InvalidDataset)?;
        let sha256 = calculate_research_hash(&dataset_id, &cases)?;
        let manifest = FrozenResearchManifest {
            dataset_id,
            schema_version: "frozen-research-v1".to_owned(),
            case_count: cases.len(),
            first_snapshot_id: first.input.snapshot_id.clone(),
            last_snapshot_id: last.input.snapshot_id.clone(),
            start_ms: first.input.observed_at_ms,
            end_ms: last.input.observed_at_ms,
            sha256,
        };
        Ok(Self { manifest, cases })
    }

    pub fn manifest(&self) -> &FrozenResearchManifest {
        &self.manifest
    }
    pub fn cases(&self) -> &[LabeledResearchCase] {
        &self.cases
    }

    pub fn verify_integrity(&self) -> Result<(), EvaluationError> {
        if self.manifest.schema_version != "frozen-research-v1"
            || self.manifest.case_count != self.cases.len()
            || self
                .cases
                .first()
                .map(|case| case.input.snapshot_id.as_str())
                != Some(self.manifest.first_snapshot_id.as_str())
            || self
                .cases
                .last()
                .map(|case| case.input.snapshot_id.as_str())
                != Some(self.manifest.last_snapshot_id.as_str())
        {
            return Err(EvaluationError::IntegrityMismatch);
        }
        let actual = calculate_research_hash(&self.manifest.dataset_id, &self.cases)?;
        if actual == self.manifest.sha256 {
            Ok(())
        } else {
            Err(EvaluationError::IntegrityMismatch)
        }
    }
}

fn calculate_research_hash(
    dataset_id: &str,
    cases: &[LabeledResearchCase],
) -> Result<String, EvaluationError> {
    let canonical = json!({
        "schema_version": "frozen-research-v1",
        "dataset_id": dataset_id,
        "cases": cases.iter().map(|case| json!({
            "snapshot_id": case.input.snapshot_id.as_str(),
            "instrument": {
                "venue": "kraken",
                "symbol": case.input.instrument.symbol(),
                "base": case.input.instrument.base(),
                "quote": case.input.instrument.quote()
            },
            "observed_at_ms": case.input.observed_at_ms,
            "evidence": case.input.evidence.iter().map(|item| json!({
                "evidence_id": item.evidence_id.as_str(),
                "source": item.source.as_str(),
                "observed_at_ms": item.observed_at_ms,
                "summary": item.summary.as_str()
            })).collect::<Vec<_>>(),
            "forward_return_bps": case.forward_return_bps,
            "horizon_minutes": case.input.horizon_minutes
        })).collect::<Vec<_>>()
    });
    let encoded = serde_json::to_vec(&canonical).map_err(|_| EvaluationError::InvalidDataset)?;
    let digest = Sha256::digest(&encoded);
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut hex, "{byte:02x}").map_err(|_| EvaluationError::InvalidDataset)?;
    }
    Ok(hex)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EvaluationConfig {
    pub directional_threshold_bps: u16,
    pub max_cases: usize,
    pub max_total_input_tokens: u64,
    pub max_total_output_tokens: u64,
    pub max_total_cost_micro_usd: u64,
}

impl Default for EvaluationConfig {
    fn default() -> Self {
        Self {
            directional_threshold_bps: 100,
            max_cases: 250,
            max_total_input_tokens: 12_000_000,
            max_total_output_tokens: 2_000_000,
            max_total_cost_micro_usd: 5_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvaluationError {
    InvalidDataset,
    IntegrityMismatch,
    InvalidConfiguration,
    BudgetExceeded,
    Coordinator(CoordinatorError),
}

impl From<CoordinatorError> for EvaluationError {
    fn from(value: CoordinatorError) -> Self {
        Self::Coordinator(value)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentScorecard {
    pub role: SpecialistRole,
    pub samples: u32,
    pub predictions: u32,
    pub correct: u32,
    pub incorrect: u32,
    pub missing: u32,
    pub accuracy_bps: u16,
    pub coverage_bps: u16,
    pub mean_confidence_bps: u16,
    /// Absolute gap between mean confidence and observed accuracy.
    pub confidence_accuracy_gap_bps: u16,
    /// Rows are realized stance; columns are predicted stance (Bullish, Neutral, Bearish).
    pub confusion_matrix: [[u32; 3]; 3],
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ResearchEvaluation {
    pub evaluation_id: String,
    pub dataset: FrozenResearchManifest,
    pub evaluation_config: EvaluationConfig,
    pub directional_threshold_bps: u16,
    pub coordinator_budget: crate::ResearchBudget,
    pub complete: bool,
    pub budget_exceeded: bool,
    pub completed_cases: usize,
    pub sessions: Vec<ResearchSession>,
    pub scorecards: Vec<AgentScorecard>,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_cost_micro_usd: u64,
    pub unknown_cost_attempts: u32,
}

#[derive(Default)]
struct ScoreAccumulator {
    samples: u32,
    predictions: u32,
    correct: u32,
    incorrect: u32,
    missing: u32,
    confidence_total: u64,
    confusion: [[u32; 3]; 3],
}

pub async fn evaluate_frozen_research_set(
    dataset: &FrozenResearchSet,
    coordinator: &ResearchCoordinator,
    specs: Vec<(AgentSpec, Arc<dyn ModelProvider>)>,
    config: EvaluationConfig,
) -> Result<ResearchEvaluation, EvaluationError> {
    dataset.verify_integrity()?;
    if config.directional_threshold_bps == 0
        || config.max_cases == 0
        || config.max_total_input_tokens == 0
        || config.max_total_output_tokens == 0
        || config.max_total_cost_micro_usd == 0
        || specs.is_empty()
        || dataset.cases.len() > config.max_cases
    {
        return Err(EvaluationError::InvalidConfiguration);
    }

    let reserved = reserve_evaluation_budget(&dataset.cases, &specs, config)?;
    let coordinator_budget = coordinator.budget();
    let mut evaluation_hash = Sha256::new();
    evaluation_hash.update(dataset.manifest.sha256.as_bytes());
    evaluation_hash.update(config.directional_threshold_bps.to_be_bytes());
    evaluation_hash.update(
        u64::try_from(config.max_cases)
            .map_err(|_| EvaluationError::InvalidConfiguration)?
            .to_be_bytes(),
    );
    evaluation_hash.update(config.max_total_input_tokens.to_be_bytes());
    evaluation_hash.update(config.max_total_output_tokens.to_be_bytes());
    evaluation_hash.update(config.max_total_cost_micro_usd.to_be_bytes());
    evaluation_hash.update(coordinator_budget.max_requests.to_be_bytes());
    evaluation_hash.update(coordinator_budget.max_total_input_tokens.to_be_bytes());
    evaluation_hash.update(coordinator_budget.max_total_output_tokens.to_be_bytes());
    evaluation_hash.update(coordinator_budget.max_total_cost_micro_usd.to_be_bytes());
    evaluation_hash.update(coordinator_budget.max_parallel.to_be_bytes());
    evaluation_hash.update(coordinator_budget.call_timeout_ms.to_be_bytes());
    evaluation_hash.update(coordinator_budget.total_timeout_ms.to_be_bytes());
    for (spec, provider) in &specs {
        evaluation_hash.update(spec.role.as_str().as_bytes());
        evaluation_hash.update(spec.model_id.as_bytes());
        evaluation_hash.update(spec.prompt_version.as_bytes());
        // Hash the actual prompt template text and the agent schema, so a
        // prompt or contract edit without a version bump still changes the
        // evaluation identity and cannot be mistaken for a prior evaluation.
        evaluation_hash
            .update(crate::prompt::system_prompt(spec.role, &spec.prompt_version).as_bytes());
        evaluation_hash.update(crate::contracts::AGENT_SCHEMA_VERSION.as_bytes());
        evaluation_hash.update(provider.provider_id().as_bytes());
        evaluation_hash.update(spec.max_input_tokens.to_be_bytes());
        evaluation_hash.update(spec.max_output_tokens.to_be_bytes());
        evaluation_hash.update(spec.pricing.input_micro_usd_per_million.to_be_bytes());
        evaluation_hash.update(spec.pricing.output_micro_usd_per_million.to_be_bytes());
    }
    let digest = evaluation_hash.finalize();
    let mut evaluation_id = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        write!(&mut evaluation_id, "{byte:02x}").map_err(|_| EvaluationError::InvalidDataset)?;
    }

    let mut sessions = Vec::with_capacity(dataset.cases.len());
    let mut total_input = 0_u64;
    let mut total_output = 0_u64;
    let mut total_cost = 0_u64;
    let mut unknown_cost_attempts = 0_u32;
    let mut budget_exceeded = false;

    // Deliberately process cases sequentially. Each case has bounded specialist
    // concurrency inside ResearchCoordinator; no unbounded task fan-out occurs.
    for case in &dataset.cases {
        let run_id = evaluation_case_run_id(&dataset.manifest.dataset_id, &case.input.snapshot_id);
        let session = coordinator
            .run(
                run_id,
                case.input.observed_at_ms,
                case.input.clone(),
                specs.clone(),
            )
            .await?;
        total_input = total_input
            .checked_add(session.input_tokens)
            .ok_or(EvaluationError::BudgetExceeded)?;
        total_output = total_output
            .checked_add(session.output_tokens)
            .ok_or(EvaluationError::BudgetExceeded)?;
        total_cost = total_cost
            .checked_add(session.estimated_cost_micro_usd)
            .ok_or(EvaluationError::BudgetExceeded)?;
        unknown_cost_attempts = unknown_cost_attempts
            .checked_add(u32::from(session.unknown_cost_attempts))
            .ok_or(EvaluationError::BudgetExceeded)?;
        budget_exceeded |= session.budget_exceeded;
        sessions.push(session);

        if total_input > config.max_total_input_tokens
            || total_output > config.max_total_output_tokens
            || total_cost > config.max_total_cost_micro_usd
        {
            budget_exceeded = true;
            break;
        }
    }

    let scorecards = score_sessions(
        &dataset.cases[..sessions.len()],
        &sessions,
        &specs,
        config.directional_threshold_bps,
    )?;
    let complete = sessions.len() == dataset.cases.len()
        && sessions.iter().all(|session| session.complete)
        && !budget_exceeded
        && total_input <= reserved.0
        && total_output <= reserved.1
        && total_cost <= reserved.2;

    Ok(ResearchEvaluation {
        evaluation_id,
        dataset: dataset.manifest.clone(),
        evaluation_config: config,
        directional_threshold_bps: config.directional_threshold_bps,
        coordinator_budget,
        complete,
        budget_exceeded,
        completed_cases: sessions.len(),
        sessions,
        scorecards,
        total_input_tokens: total_input,
        total_output_tokens: total_output,
        total_cost_micro_usd: total_cost,
        unknown_cost_attempts,
    })
}

fn evaluation_case_run_id(dataset_id: &str, snapshot_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(dataset_id.as_bytes());
    hasher.update([0]);
    hasher.update(snapshot_id.as_bytes());
    let digest = hasher.finalize();
    let mut output = String::with_capacity(69);
    output.push_str("case-");
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn reserve_evaluation_budget(
    cases: &[LabeledResearchCase],
    specs: &[(AgentSpec, Arc<dyn ModelProvider>)],
    config: EvaluationConfig,
) -> Result<(u64, u64, u64), EvaluationError> {
    let mut seen_roles = BTreeSet::new();
    let mut per_case_input = 0_u64;
    let mut per_case_output = 0_u64;
    let mut per_case_cost = 0_u64;
    for (spec, _) in specs {
        if !seen_roles.insert(spec.role)
            || spec.max_input_tokens == 0
            || spec.max_output_tokens == 0
        {
            return Err(EvaluationError::InvalidConfiguration);
        }
        per_case_input = per_case_input
            .checked_add(u64::from(spec.max_input_tokens))
            .ok_or(EvaluationError::BudgetExceeded)?;
        per_case_output = per_case_output
            .checked_add(u64::from(spec.max_output_tokens))
            .ok_or(EvaluationError::BudgetExceeded)?;
        let cost = spec
            .pricing
            .cost_micro_usd(ProviderUsage {
                input_tokens: u64::from(spec.max_input_tokens),
                output_tokens: u64::from(spec.max_output_tokens),
            })
            .ok_or(EvaluationError::BudgetExceeded)?;
        per_case_cost = per_case_cost
            .checked_add(cost)
            .ok_or(EvaluationError::BudgetExceeded)?;
    }
    let multiplier = u64::try_from(cases.len()).map_err(|_| EvaluationError::BudgetExceeded)?;
    let reserved_input = per_case_input
        .checked_mul(multiplier)
        .ok_or(EvaluationError::BudgetExceeded)?;
    let reserved_output = per_case_output
        .checked_mul(multiplier)
        .ok_or(EvaluationError::BudgetExceeded)?;
    let reserved_cost = per_case_cost
        .checked_mul(multiplier)
        .ok_or(EvaluationError::BudgetExceeded)?;
    if reserved_input > config.max_total_input_tokens
        || reserved_output > config.max_total_output_tokens
        || reserved_cost > config.max_total_cost_micro_usd
    {
        return Err(EvaluationError::BudgetExceeded);
    }
    Ok((reserved_input, reserved_output, reserved_cost))
}

fn score_sessions(
    cases: &[LabeledResearchCase],
    sessions: &[ResearchSession],
    specs: &[(AgentSpec, Arc<dyn ModelProvider>)],
    threshold_bps: u16,
) -> Result<Vec<AgentScorecard>, EvaluationError> {
    let mut accumulators = BTreeMap::new();
    for (spec, _) in specs {
        accumulators.insert(spec.role, ScoreAccumulator::default());
    }
    for (case, session) in cases.iter().zip(sessions) {
        let actual = if case.forward_return_bps > i64::from(threshold_bps) {
            AgentStance::Bullish
        } else if case.forward_return_bps < -i64::from(threshold_bps) {
            AgentStance::Bearish
        } else {
            AgentStance::Neutral
        };
        let actual_index = stance_index(actual);
        for spec in specs {
            let accumulator = accumulators
                .get_mut(&spec.0.role)
                .ok_or(EvaluationError::InvalidConfiguration)?;
            accumulator.samples = accumulator.samples.saturating_add(1);
            let outcome = session
                .outcomes
                .iter()
                .find(|outcome| outcome.role == spec.0.role);
            let Some(analysis) = outcome.and_then(|outcome| outcome.analysis.as_ref()) else {
                accumulator.missing = accumulator.missing.saturating_add(1);
                continue;
            };
            let predicted_index = stance_index(analysis.stance);
            accumulator.confusion[actual_index][predicted_index] =
                accumulator.confusion[actual_index][predicted_index].saturating_add(1);
            accumulator.predictions = accumulator.predictions.saturating_add(1);
            accumulator.confidence_total = accumulator
                .confidence_total
                .saturating_add(u64::from(analysis.confidence_bps));
            if analysis.stance == actual {
                accumulator.correct = accumulator.correct.saturating_add(1);
            } else {
                accumulator.incorrect = accumulator.incorrect.saturating_add(1);
            }
        }
    }

    let mut scorecards = Vec::with_capacity(specs.len());
    for (role, acc) in accumulators {
        let accuracy_bps = ratio_bps(acc.correct, acc.predictions);
        let coverage_bps = ratio_bps(acc.predictions, acc.samples);
        let mean_confidence_bps = if acc.predictions == 0 {
            0
        } else {
            u16::try_from(acc.confidence_total / u64::from(acc.predictions)).unwrap_or(u16::MAX)
        };
        let confidence_accuracy_gap_bps = mean_confidence_bps.abs_diff(accuracy_bps);
        scorecards.push(AgentScorecard {
            role,
            samples: acc.samples,
            predictions: acc.predictions,
            correct: acc.correct,
            incorrect: acc.incorrect,
            missing: acc.missing,
            accuracy_bps,
            coverage_bps,
            mean_confidence_bps,
            confidence_accuracy_gap_bps,
            confusion_matrix: acc.confusion,
        });
    }
    Ok(scorecards)
}

fn ratio_bps(numerator: u32, denominator: u32) -> u16 {
    if denominator == 0 {
        return 0;
    }
    let value = u64::from(numerator).saturating_mul(10_000) / u64::from(denominator);
    u16::try_from(value).unwrap_or(10_000)
}

fn stance_index(stance: AgentStance) -> usize {
    match stance {
        AgentStance::Bullish => 0,
        AgentStance::Neutral => 1,
        AgentStance::Bearish => 2,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::sync::Arc;

    use futures_util::future::BoxFuture;
    use serde_json::json;

    use super::{
        EvaluationConfig, FrozenResearchSet, LabeledResearchCase, evaluate_frozen_research_set,
    };
    use crate::contracts::{
        AGENT_SCHEMA_VERSION, AgentSpec, EvidenceItem, ModelPricing, ResearchBudget, SpecialistRole,
    };
    use crate::coordinator::ResearchCoordinator;
    use crate::providers::{
        ModelProvider, ProviderError, ProviderRequest, ProviderResponse, ProviderUsage,
    };
    use trading_domain::{InstrumentId, Venue};

    struct EvaluationProvider {
        seen_prompts: Arc<tokio::sync::Mutex<Vec<String>>>,
    }
    impl ModelProvider for EvaluationProvider {
        fn provider_id(&self) -> &'static str {
            "evaluation-fixture"
        }
        fn complete<'a>(
            &'a self,
            request: ProviderRequest,
        ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
            Box::pin(async move {
                self.seen_prompts
                    .lock()
                    .await
                    .push(request.user_prompt.clone());
                let role = request
                    .user_prompt
                    .split("\"role\":\"")
                    .nth(1)
                    .and_then(|value| value.split('"').next())
                    .unwrap_or("technical");
                let output = json!({
                    "schema_version": AGENT_SCHEMA_VERSION,
                    "role": role,
                    "snapshot_id": "eval-snapshot-1",
                    "stance": "bullish",
                    "confidence_bps": 8000,
                    "horizon_minutes": 60,
                    "thesis": "The supplied evidence is positive.",
                    "evidence": [{"evidence_id":"e1","rationale":"The supplied source was considered."}],
                    "risks": [],
                    "missing_information": []
                }).to_string();
                Ok(ProviderResponse {
                    content: output,
                    usage: ProviderUsage {
                        input_tokens: 100,
                        output_tokens: 40,
                    },
                    provider_status: "completed".to_owned(),
                    finish_reason: Some("stop".to_owned()),
                    tool_calls_returned: false,
                    unsupported_content_returned: false,
                    provider_reported_model_id: Some("fixture".to_owned()),
                })
            })
        }
    }

    fn make_case(snapshot: &str, timestamp: i64, forward_return_bps: i64) -> LabeledResearchCase {
        LabeledResearchCase {
            input: crate::ResearchInput {
                snapshot_id: snapshot.to_owned(),
                instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                    .expect("instrument"),
                observed_at_ms: timestamp,
                horizon_minutes: 60,
                evidence: vec![EvidenceItem {
                    evidence_id: "e1".to_owned(),
                    source: "frozen-fixture".to_owned(),
                    observed_at_ms: timestamp,
                    summary: "Price structure at the historical snapshot.".to_owned(),
                }],
            },
            forward_return_bps,
        }
    }

    #[test]
    fn case_run_id_is_bounded_and_snapshot_specific() {
        let first = super::evaluation_case_run_id(&"d".repeat(48), &"s".repeat(128));
        let second = super::evaluation_case_run_id(&"d".repeat(48), &"x".repeat(128));
        assert_eq!(first.len(), 69);
        assert_ne!(first, second);
        assert!(first.starts_with("case-"));
    }

    #[test]
    fn frozen_research_set_hash_is_stable_and_covers_labels() {
        let cases = vec![
            make_case("case-1", 1_000, 200),
            make_case("case-2", 2_000, -200),
        ];
        let a = FrozenResearchSet::freeze("research-v1", cases.clone()).expect("freeze");
        let b = FrozenResearchSet::freeze("research-v1", cases.clone()).expect("freeze");
        assert_eq!(a.manifest().sha256, b.manifest().sha256);
        let changed = FrozenResearchSet::freeze(
            "research-v1",
            vec![
                make_case("case-1", 1_000, -200),
                make_case("case-2", 2_000, -200),
            ],
        )
        .expect("freeze");
        assert_ne!(a.manifest().sha256, changed.manifest().sha256);
        assert!(a.verify_integrity().is_ok());
    }

    #[tokio::test]
    async fn evaluation_does_not_leak_forward_labels_into_prompts() {
        let dataset = FrozenResearchSet::freeze(
            "evaluation-fixture",
            vec![make_case("eval-snapshot-1", 1_000, 250)],
        )
        .expect("dataset");
        let spec = AgentSpec {
            role: SpecialistRole::Technical,
            model_id: "fixture".to_owned(),
            prompt_version: "v1".to_owned(),
            max_input_tokens: 8_000,
            max_output_tokens: 256,
            pricing: ModelPricing {
                input_micro_usd_per_million: 100_000,
                output_micro_usd_per_million: 200_000,
            },
        };
        let coordinator = ResearchCoordinator::new(ResearchBudget::default()).expect("coordinator");
        let seen_prompts = Arc::new(tokio::sync::Mutex::new(Vec::new()));
        let result = evaluate_frozen_research_set(
            &dataset,
            &coordinator,
            vec![(
                spec,
                Arc::new(EvaluationProvider {
                    seen_prompts: Arc::clone(&seen_prompts),
                }) as Arc<dyn ModelProvider>,
            )],
            EvaluationConfig {
                max_cases: 1,
                max_total_input_tokens: 8_000,
                max_total_output_tokens: 256,
                max_total_cost_micro_usd: 1_000,
                ..EvaluationConfig::default()
            },
        )
        .await
        .expect("evaluation");
        assert!(result.complete);
        assert_eq!(result.scorecards[0].correct, 1);
        assert_eq!(result.scorecards[0].accuracy_bps, 10_000);
        assert_eq!(result.dataset.case_count, 1);
        assert_eq!(result.evaluation_config.max_total_input_tokens, 8_000);
        assert_eq!(result.coordinator_budget, coordinator.budget());
        assert_eq!(result.unknown_cost_attempts, 0);
        let prompts = seen_prompts.lock().await;
        assert_eq!(prompts.len(), 1);
        assert!(!prompts[0].contains("forward_return_bps"));
        assert!(!prompts[0].contains("250"));
        assert!(
            !result.sessions[0].outcomes[0]
                .analysis
                .as_ref()
                .expect("analysis")
                .thesis
                .contains("250")
        );
    }
}
