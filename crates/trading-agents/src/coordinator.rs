use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures_util::{StreamExt, stream};
use tokio::time::timeout;

use crate::contracts::{
    AgentFailure, AgentOutcome, AgentRunRecord, AgentSpec, AgentStance, MAX_SPECIALISTS,
    ResearchBudget, ResearchInput, ResearchSession, ResearchSummary, SpecialistRole, SummaryStance,
    parse_analysis, valid_identifier,
};
use crate::prompt::{system_prompt, user_prompt};
use crate::providers::{ModelProvider, ProviderError, ProviderRequest, ProviderUsage};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoordinatorError {
    InvalidRunId,
    InvalidTimestamp,
    InvalidBudget,
    InvalidInput,
    InvalidBindings,
    BudgetExceeded,
    InputTooLarge,
}

pub struct ResearchCoordinator {
    budget: ResearchBudget,
}

impl ResearchCoordinator {
    pub const fn budget(&self) -> ResearchBudget {
        self.budget
    }

    pub fn new(budget: ResearchBudget) -> Result<Self, CoordinatorError> {
        if budget.max_requests == 0
            || budget.max_parallel == 0
            || budget.call_timeout_ms == 0
            || budget.total_timeout_ms == 0
            || budget.max_total_input_tokens == 0
            || budget.max_total_output_tokens == 0
            || budget.max_total_cost_micro_usd == 0
            || budget.max_parallel > 8
        {
            return Err(CoordinatorError::InvalidBudget);
        }
        Ok(Self { budget })
    }

    /// Run independent specialists with bounded concurrency and a total deadline.
    /// The caller supplies the UTC start timestamp; this function does not read
    /// the wall clock or persist state. Dropping the timed-out stream cancels
    /// in-flight provider futures.
    pub async fn run(
        &self,
        run_id: impl Into<String>,
        as_of_ms: i64,
        input: ResearchInput,
        specs: Vec<(AgentSpec, Arc<dyn ModelProvider>)>,
    ) -> Result<ResearchSession, CoordinatorError> {
        let run_id = run_id.into();
        if !valid_identifier(&run_id, 128) {
            return Err(CoordinatorError::InvalidRunId);
        }
        if as_of_ms < 0 || as_of_ms != input.observed_at_ms {
            return Err(CoordinatorError::InvalidTimestamp);
        }
        input
            .validate()
            .map_err(|_| CoordinatorError::InvalidInput)?;
        self.validate_plan(&input, &specs)?;

        let mut expected = Vec::with_capacity(specs.len());
        let mut started_flags = Vec::with_capacity(specs.len());
        for (index, (spec, _)) in specs.iter().enumerate() {
            let started = Arc::new(AtomicBool::new(false));
            expected.push((index, spec.role, Arc::clone(&started)));
            started_flags.push(started);
        }
        let input = Arc::new(input);
        let concurrency = usize::from(self.budget.max_parallel);
        let call_timeout = Duration::from_millis(self.budget.call_timeout_ms);
        let total_timeout = Duration::from_millis(self.budget.total_timeout_ms);
        let start = Instant::now();

        let mut tasks = stream::iter(specs.into_iter().enumerate().map(
            |(index, (spec, provider))| {
                let input = Arc::clone(&input);
                let started = Arc::clone(&started_flags[index]);
                async move {
                    started.store(true, Ordering::SeqCst);
                    let outcome =
                        execute_agent(spec, provider, input, as_of_ms, call_timeout).await;
                    (index, outcome)
                }
            },
        ))
        .buffer_unordered(concurrency);

        let mut collected = BTreeMap::new();
        loop {
            let remaining = total_timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                break;
            }
            match timeout(remaining, tasks.next()).await {
                Ok(Some((index, outcome))) => {
                    collected.insert(index, outcome);
                }
                Ok(None) => break,
                Err(_) => break,
            }
        }
        // Dropping the stream cancels outstanding provider futures. No detached
        // task can continue consuming tokens or mutate application state.
        drop(tasks);

        let mut outcomes = Vec::with_capacity(expected.len());
        for (index, role, started) in expected {
            let outcome = collected.remove(&index).unwrap_or_else(|| AgentOutcome {
                role,
                analysis: None,
                failure: Some(AgentFailure::CancelledBySessionTimeout),
                // A future that never entered its wrapper could not have sent a
                // provider request, so it must not count as unknown billed work.
                cost_unknown: started.load(Ordering::SeqCst),
                run: None,
            });
            outcomes.push(outcome);
        }

        let total_latency_ms = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
        let mut summary = summarize(&outcomes);
        let all_succeeded = outcomes.iter().all(|outcome| outcome.analysis.is_some());
        let input_tokens = outcomes
            .iter()
            .filter_map(|outcome| outcome.run.as_ref())
            .try_fold(0_u64, |total, record| {
                total.checked_add(record.usage.input_tokens)
            })
            .ok_or(CoordinatorError::BudgetExceeded)?;
        let output_tokens = outcomes
            .iter()
            .filter_map(|outcome| outcome.run.as_ref())
            .try_fold(0_u64, |total, record| {
                total.checked_add(record.usage.output_tokens)
            })
            .ok_or(CoordinatorError::BudgetExceeded)?;
        let estimated_cost_micro_usd = outcomes
            .iter()
            .filter_map(|outcome| outcome.run.as_ref())
            .try_fold(0_u64, |total, record| {
                total.checked_add(record.estimated_cost_micro_usd)
            })
            .ok_or(CoordinatorError::BudgetExceeded)?;
        let unknown_cost_attempts = u16::try_from(
            outcomes
                .iter()
                .filter(|outcome| outcome.cost_unknown)
                .count(),
        )
        .unwrap_or(u16::MAX);
        let budget_exceeded = input_tokens > self.budget.max_total_input_tokens
            || output_tokens > self.budget.max_total_output_tokens
            || estimated_cost_micro_usd > self.budget.max_total_cost_micro_usd;
        if budget_exceeded {
            summary.stance = SummaryStance::InsufficientEvidence;
            summary.agreement_bps = 0;
        }
        let complete = all_succeeded && !budget_exceeded;

        Ok(ResearchSession {
            run_id,
            snapshot_id: input.snapshot_id.clone(),
            as_of_ms,
            budget: self.budget,
            total_latency_ms,
            complete,
            outcomes,
            summary,
            input_tokens,
            output_tokens,
            estimated_cost_micro_usd,
            unknown_cost_attempts,
            budget_exceeded,
            research_only: true,
        })
    }

    fn validate_plan(
        &self,
        input: &ResearchInput,
        specs: &[(AgentSpec, Arc<dyn ModelProvider>)],
    ) -> Result<(), CoordinatorError> {
        if specs.is_empty()
            || specs.len() > MAX_SPECIALISTS
            || specs.len() > usize::from(self.budget.max_requests)
        {
            return Err(CoordinatorError::InvalidBindings);
        }
        let mut roles = BTreeSet::new();
        let mut total_input = 0_u64;
        let mut total_output = 0_u64;
        let mut reserved_cost = 0_u64;

        for (spec, _) in specs {
            if !roles.insert(spec.role)
                || !valid_identifier(&spec.model_id, 128)
                || !valid_identifier(&spec.prompt_version, 64)
                || spec.max_input_tokens == 0
                || spec.max_output_tokens == 0
            {
                return Err(CoordinatorError::InvalidBindings);
            }
            let sys = system_prompt(spec.role, &spec.prompt_version);
            let usr = user_prompt(input, spec.role);
            let schema_bytes = serde_json::to_vec(&crate::response_json_schema())
                .map_err(|_| CoordinatorError::InputTooLarge)?
                .len();
            let estimated_prompt_bytes = sys
                .len()
                .checked_add(usr.len())
                .and_then(|value| value.checked_add(schema_bytes))
                .ok_or(CoordinatorError::InputTooLarge)?;
            // Conservative preflight: UTF-8 bytes are an upper bound for
            // token count, including inputs with mostly non-ASCII characters.
            let estimated_input_tokens = u64::try_from(estimated_prompt_bytes)
                .map_err(|_| CoordinatorError::InputTooLarge)?;
            if estimated_input_tokens > u64::from(spec.max_input_tokens) {
                return Err(CoordinatorError::InputTooLarge);
            }
            total_input = total_input
                .checked_add(u64::from(spec.max_input_tokens))
                .ok_or(CoordinatorError::BudgetExceeded)?;
            total_output = total_output
                .checked_add(u64::from(spec.max_output_tokens))
                .ok_or(CoordinatorError::BudgetExceeded)?;
            let worst_case = spec
                .pricing
                .cost_micro_usd(ProviderUsage {
                    input_tokens: u64::from(spec.max_input_tokens),
                    output_tokens: u64::from(spec.max_output_tokens),
                })
                .ok_or(CoordinatorError::BudgetExceeded)?;
            reserved_cost = reserved_cost
                .checked_add(worst_case)
                .ok_or(CoordinatorError::BudgetExceeded)?;
        }
        if total_input > self.budget.max_total_input_tokens
            || total_output > self.budget.max_total_output_tokens
            || reserved_cost > self.budget.max_total_cost_micro_usd
        {
            return Err(CoordinatorError::BudgetExceeded);
        }
        Ok(())
    }
}

async fn execute_agent(
    spec: AgentSpec,
    provider: Arc<dyn ModelProvider>,
    input: Arc<ResearchInput>,
    as_of_ms: i64,
    call_timeout: Duration,
) -> AgentOutcome {
    let role = spec.role;
    let provider_id = provider.provider_id().to_owned();
    let model_id = spec.model_id.clone();
    let prompt_version = spec.prompt_version.clone();
    let request = ProviderRequest {
        model_id: model_id.clone(),
        system_prompt: system_prompt(role, &prompt_version),
        user_prompt: user_prompt(&input, role),
        max_output_tokens: spec.max_output_tokens,
        json_schema: crate::response_json_schema(),
    };
    let started = Instant::now();
    let response = match timeout(call_timeout, provider.complete(request)).await {
        Err(_) => return failed(role, AgentFailure::TimedOut),
        Ok(Err(error)) => return failed(role, map_provider_error(error)),
        Ok(Ok(response)) => response,
    };
    let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let Some(cost) = spec.pricing.cost_micro_usd(response.usage) else {
        return failed(role, AgentFailure::CostBudgetExceeded);
    };
    let run = AgentRunRecord {
        role,
        provider_id,
        model_id,
        provider_reported_model_id: response.provider_reported_model_id.clone(),
        provider_status: response.provider_status.clone(),
        provider_finish_reason: response.finish_reason.clone(),
        unsupported_content_returned: response.unsupported_content_returned,
        prompt_version,
        snapshot_id: input.snapshot_id.clone(),
        as_of_ms,
        latency_ms,
        usage: response.usage,
        estimated_cost_micro_usd: cost,
        tools_enabled: false,
        tool_calls_returned: response.tool_calls_returned,
    };

    if response.tool_calls_returned {
        return failed_with_run(role, AgentFailure::ToolUseBlocked, run);
    }
    if response.unsupported_content_returned {
        return failed_with_run(role, AgentFailure::ProviderProtocolError, run);
    }
    if matches!(
        response.finish_reason.as_deref(),
        Some("length" | "max_tokens")
    ) {
        return failed_with_run(role, AgentFailure::OutputTokenLimitExceeded, run);
    }
    if response.provider_status != "completed" {
        return failed_with_run(role, AgentFailure::ProviderIncomplete, run);
    }
    if response.usage.input_tokens > u64::from(spec.max_input_tokens) {
        return failed_with_run(role, AgentFailure::InputTokenLimitExceeded, run);
    }
    if response.usage.output_tokens > u64::from(spec.max_output_tokens) {
        return failed_with_run(role, AgentFailure::OutputTokenLimitExceeded, run);
    }
    let allowed_evidence = input.evidence_ids();
    let analysis = match parse_analysis(
        &response.content,
        role,
        &input.snapshot_id,
        input.horizon_minutes,
        &allowed_evidence,
    ) {
        Ok(value) => value,
        Err(crate::contracts::ParseError::InvalidJson) => {
            return failed_with_run(role, AgentFailure::InvalidJson, run);
        }
        Err(crate::contracts::ParseError::SnapshotMismatch) => {
            return failed_with_run(role, AgentFailure::SnapshotMismatch, run);
        }
        Err(crate::contracts::ParseError::EvidenceReferenceRejected) => {
            return failed_with_run(role, AgentFailure::EvidenceReferenceRejected, run);
        }
        Err(crate::contracts::ParseError::HorizonMismatch) => {
            return failed_with_run(role, AgentFailure::InvalidSchema, run);
        }
        Err(crate::contracts::ParseError::InvalidSchema) => {
            return failed_with_run(role, AgentFailure::InvalidSchema, run);
        }
    };
    AgentOutcome {
        role,
        analysis: Some(analysis),
        failure: None,
        cost_unknown: false,
        run: Some(run),
    }
}

fn failed(role: SpecialistRole, failure: AgentFailure) -> AgentOutcome {
    AgentOutcome {
        role,
        analysis: None,
        failure: Some(failure),
        cost_unknown: true,
        run: None,
    }
}

fn failed_with_run(
    role: SpecialistRole,
    failure: AgentFailure,
    run: AgentRunRecord,
) -> AgentOutcome {
    AgentOutcome {
        role,
        analysis: None,
        failure: Some(failure),
        cost_unknown: false,
        run: Some(run),
    }
}

fn map_provider_error(error: ProviderError) -> AgentFailure {
    match error {
        ProviderError::InvalidConfiguration => AgentFailure::ProviderProtocolError,
        ProviderError::Transport => AgentFailure::ProviderUnavailable,
        ProviderError::HttpStatus(401 | 403) => AgentFailure::ProviderRejected,
        ProviderError::HttpStatus(429 | 500..=599) => AgentFailure::ProviderUnavailable,
        ProviderError::HttpStatus(_) => AgentFailure::ProviderProtocolError,
        ProviderError::ResponseTooLarge | ProviderError::InvalidResponse => {
            AgentFailure::ProviderProtocolError
        }
        ProviderError::ToolUseBlocked => AgentFailure::ToolUseBlocked,
    }
}

fn summarize(outcomes: &[AgentOutcome]) -> ResearchSummary {
    let mut bullish = 0_u16;
    let mut neutral = 0_u16;
    let mut bearish = 0_u16;
    for outcome in outcomes {
        match outcome.analysis.as_ref().map(|analysis| analysis.stance) {
            Some(AgentStance::Bullish) => bullish = bullish.saturating_add(1),
            Some(AgentStance::Neutral) => neutral = neutral.saturating_add(1),
            Some(AgentStance::Bearish) => bearish = bearish.saturating_add(1),
            None => {}
        }
    }
    let successful = bullish.saturating_add(neutral).saturating_add(bearish);
    let expected = u16::try_from(outcomes.len()).unwrap_or(u16::MAX);
    let incomplete = usize::from(successful) != outcomes.len();
    let disagreement = bullish > 0 && bearish > 0;
    let (stance, largest) = if incomplete || successful == 0 {
        (
            SummaryStance::InsufficientEvidence,
            bullish.max(neutral).max(bearish),
        )
    } else if bullish > successful / 2 {
        (SummaryStance::Bullish, bullish)
    } else if bearish > successful / 2 {
        (SummaryStance::Bearish, bearish)
    } else if neutral > successful / 2 {
        (SummaryStance::Neutral, neutral)
    } else {
        (SummaryStance::Mixed, bullish.max(neutral).max(bearish))
    };
    let agreement_bps = if successful == 0 {
        0
    } else {
        let value = u32::from(largest).saturating_mul(10_000) / u32::from(successful);
        u16::try_from(value).unwrap_or(10_000)
    };
    ResearchSummary {
        stance,
        bullish_count: bullish,
        neutral_count: neutral,
        bearish_count: bearish,
        successful_agents: successful,
        expected_agents: expected,
        agreement_bps,
        has_disagreement: disagreement,
        research_only: true,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use futures_util::future::BoxFuture;
    use serde_json::json;

    use crate::contracts::{
        AGENT_SCHEMA_VERSION, AgentFailure, AgentSpec, EvidenceItem, ModelPricing, ResearchBudget,
        ResearchInput, SpecialistRole, SummaryStance,
    };
    use crate::providers::{
        ModelProvider, ProviderError, ProviderRequest, ProviderResponse, ProviderUsage,
    };

    use super::ResearchCoordinator;
    use trading_domain::{InstrumentId, Venue};

    struct FakeProvider {
        active: Arc<AtomicUsize>,
        peak: Arc<AtomicUsize>,
        delay: Duration,
        invalid_output: bool,
    }

    impl ModelProvider for FakeProvider {
        fn provider_id(&self) -> &'static str {
            "fake"
        }

        fn complete<'a>(
            &'a self,
            request: ProviderRequest,
        ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
            Box::pin(async move {
                let active = self.active.fetch_add(1, Ordering::SeqCst) + 1;
                self.peak.fetch_max(active, Ordering::SeqCst);
                tokio::time::sleep(self.delay).await;
                self.active.fetch_sub(1, Ordering::SeqCst);
                let content = if self.invalid_output {
                    r#"{"approve_order":true}"#.to_owned()
                } else {
                    json!({
                        "schema_version": AGENT_SCHEMA_VERSION,
                        "role": request.user_prompt.split("\"role\":\"").nth(1)
                            .and_then(|tail| tail.split('"').next()).unwrap_or("technical"),
                        "snapshot_id": "snapshot-001",
                        "stance": "bullish",
                        "confidence_bps": 7000,
                        "horizon_minutes": 60,
                        "thesis": "Evidence is directionally positive.",
                        "evidence": [{"evidence_id":"e1","rationale":"The source record supports this observation."}],
                        "risks": [],
                        "missing_information": []
                    }).to_string()
                };
                Ok(ProviderResponse {
                    content,
                    usage: ProviderUsage {
                        input_tokens: 100,
                        output_tokens: 50,
                    },
                    provider_status: "completed".to_owned(),
                    finish_reason: Some("stop".to_owned()),
                    tool_calls_returned: false,
                    unsupported_content_returned: false,
                    provider_reported_model_id: Some("fixture-model".to_owned()),
                })
            })
        }
    }

    fn input() -> ResearchInput {
        ResearchInput {
            snapshot_id: "snapshot-001".to_owned(),
            instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD")
                .expect("instrument"),
            observed_at_ms: 1_000,
            horizon_minutes: 60,
            evidence: vec![EvidenceItem {
                evidence_id: "e1".to_owned(),
                source: "fixture".to_owned(),
                observed_at_ms: 900,
                summary: "Completed candle close and observed ticker support".to_owned(),
            }],
        }
    }

    // The conservative preflight counts the full system prompt, the user
    // prompt and the re-serialized JSON schema as an upper bound on input
    // tokens (~2.9 KiB for this fixture), so the fixture budget must exceed
    // that estimate. Operators must size real budgets the same way.
    fn spec(role: SpecialistRole) -> AgentSpec {
        AgentSpec {
            role,
            model_id: "fixture-model".to_owned(),
            prompt_version: "agent-v1".to_owned(),
            max_input_tokens: 4_000,
            max_output_tokens: 256,
            pricing: ModelPricing {
                input_micro_usd_per_million: 100_000,
                output_micro_usd_per_million: 200_000,
            },
        }
    }

    #[tokio::test]
    async fn coordinator_rejects_a_reference_time_that_differs_from_snapshot_time() {
        let agents = vec![(
            spec(SpecialistRole::Technical),
            Arc::new(FakeProvider {
                active: Arc::new(AtomicUsize::new(0)),
                peak: Arc::new(AtomicUsize::new(0)),
                delay: Duration::from_millis(1),
                invalid_output: false,
            }) as Arc<dyn ModelProvider>,
        )];
        let coordinator = ResearchCoordinator::new(ResearchBudget::default()).expect("coordinator");
        assert_eq!(
            coordinator
                .run("wrong-as-of", 1_001, input(), agents)
                .await
                .err(),
            Some(super::CoordinatorError::InvalidTimestamp),
        );
    }

    #[tokio::test]
    async fn orchestration_is_bounded_and_snapshot_provenance_is_preserved() {
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let make = || {
            Arc::new(FakeProvider {
                active: Arc::clone(&active),
                peak: Arc::clone(&peak),
                delay: Duration::from_millis(10),
                invalid_output: false,
            }) as Arc<dyn ModelProvider>
        };
        let agents = vec![
            (spec(SpecialistRole::MarketRegime), make()),
            (spec(SpecialistRole::Technical), make()),
            (spec(SpecialistRole::RiskCritic), make()),
        ];
        let budget = ResearchBudget {
            max_parallel: 2,
            ..ResearchBudget::default()
        };
        let coordinator = ResearchCoordinator::new(budget).expect("coordinator");
        let session = coordinator
            .run("run-1", 1_000, input(), agents)
            .await
            .expect("session");
        assert!(session.complete);
        assert_eq!(session.snapshot_id, "snapshot-001");
        assert_eq!(session.outcomes.len(), 3);
        assert!(peak.load(Ordering::SeqCst) <= 2);
        assert!(session.outcomes.iter().all(|item| {
            item.analysis
                .as_ref()
                .is_some_and(|report| report.snapshot_id == "snapshot-001")
                && item
                    .run
                    .as_ref()
                    .is_some_and(|record| !record.tools_enabled)
        }));
        assert_eq!(session.summary.stance, crate::SummaryStance::Bullish);
    }

    #[tokio::test]
    async fn budget_is_reserved_before_any_provider_call() {
        let calls = Arc::new(AtomicUsize::new(0));
        struct CountProvider(Arc<AtomicUsize>);
        impl ModelProvider for CountProvider {
            fn provider_id(&self) -> &'static str {
                "count"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                Box::pin(async move {
                    self.0.fetch_add(1, Ordering::SeqCst);
                    Err(ProviderError::Transport)
                })
            }
        }
        let mut expensive = spec(SpecialistRole::Technical);
        expensive.max_input_tokens = 40_000;
        expensive.max_output_tokens = 2_000;
        let agents = vec![(
            expensive,
            Arc::new(CountProvider(Arc::clone(&calls))) as Arc<dyn ModelProvider>,
        )];
        let budget = ResearchBudget {
            max_total_cost_micro_usd: 1,
            ..ResearchBudget::default()
        };
        let coordinator = ResearchCoordinator::new(budget).expect("coordinator");
        assert_eq!(
            coordinator.run("run-2", 1_000, input(), agents).await.err(),
            Some(super::CoordinatorError::BudgetExceeded),
        );
        assert_eq!(calls.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn per_call_timeout_drops_the_provider_future() {
        struct DropSignal(Arc<AtomicUsize>);
        impl Drop for DropSignal {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        struct SlowProvider {
            dropped: Arc<AtomicUsize>,
        }
        impl ModelProvider for SlowProvider {
            fn provider_id(&self) -> &'static str {
                "slow-provider"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                let dropped = Arc::clone(&self.dropped);
                Box::pin(async move {
                    let _signal = DropSignal(dropped);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    Err(ProviderError::Transport)
                })
            }
        }
        let dropped = Arc::new(AtomicUsize::new(0));
        let agents = vec![(
            spec(SpecialistRole::Technical),
            Arc::new(SlowProvider {
                dropped: Arc::clone(&dropped),
            }) as Arc<dyn ModelProvider>,
        )];
        let budget = ResearchBudget {
            call_timeout_ms: 20,
            total_timeout_ms: 250,
            ..ResearchBudget::default()
        };
        let coordinator = ResearchCoordinator::new(budget).expect("coordinator");
        let session = coordinator
            .run("run-call-timeout", 1_000, input(), agents)
            .await
            .expect("session");
        assert!(!session.complete);
        assert_eq!(session.outcomes[0].failure, Some(AgentFailure::TimedOut));
        assert!(session.outcomes[0].cost_unknown);
        assert_eq!(session.unknown_cost_attempts, 1);
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn session_deadline_drops_all_in_flight_provider_futures() {
        struct DropSignal(Arc<AtomicUsize>);
        impl Drop for DropSignal {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        struct SlowProvider {
            dropped: Arc<AtomicUsize>,
        }
        impl ModelProvider for SlowProvider {
            fn provider_id(&self) -> &'static str {
                "slow-session-provider"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                let dropped = Arc::clone(&self.dropped);
                Box::pin(async move {
                    let _signal = DropSignal(dropped);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    Err(ProviderError::Transport)
                })
            }
        }
        let dropped = Arc::new(AtomicUsize::new(0));
        let agents = vec![
            (
                spec(SpecialistRole::Technical),
                Arc::new(SlowProvider {
                    dropped: Arc::clone(&dropped),
                }) as Arc<dyn ModelProvider>,
            ),
            (
                spec(SpecialistRole::MarketRegime),
                Arc::new(SlowProvider {
                    dropped: Arc::clone(&dropped),
                }) as Arc<dyn ModelProvider>,
            ),
        ];
        let budget = ResearchBudget {
            max_parallel: 2,
            call_timeout_ms: 5_000,
            total_timeout_ms: 25,
            ..ResearchBudget::default()
        };
        let coordinator = ResearchCoordinator::new(budget).expect("coordinator");
        let session = coordinator
            .run("run-session-timeout", 1_000, input(), agents)
            .await
            .expect("session");
        assert!(!session.complete);
        assert!(session.outcomes.iter().all(|outcome| {
            outcome.failure == Some(AgentFailure::CancelledBySessionTimeout) && outcome.cost_unknown
        }));
        assert_eq!(session.unknown_cost_attempts, 2);
        assert_eq!(dropped.load(Ordering::SeqCst), 2);
        assert_eq!(session.summary.stance, SummaryStance::InsufficientEvidence);
    }

    #[tokio::test]
    async fn session_timeout_does_not_count_queued_never_started_agents_as_billable() {
        struct DropSignal(Arc<AtomicUsize>);
        impl Drop for DropSignal {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::SeqCst);
            }
        }
        struct SlowProvider {
            dropped: Arc<AtomicUsize>,
        }
        impl ModelProvider for SlowProvider {
            fn provider_id(&self) -> &'static str {
                "queued-timeout-provider"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                let dropped = Arc::clone(&self.dropped);
                Box::pin(async move {
                    let _signal = DropSignal(dropped);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    Err(ProviderError::Transport)
                })
            }
        }
        let dropped = Arc::new(AtomicUsize::new(0));
        let make_provider = || {
            Arc::new(SlowProvider {
                dropped: Arc::clone(&dropped),
            }) as Arc<dyn ModelProvider>
        };
        let agents = vec![
            (spec(SpecialistRole::Technical), make_provider()),
            (spec(SpecialistRole::MarketRegime), make_provider()),
            (spec(SpecialistRole::RiskCritic), make_provider()),
        ];
        let budget = ResearchBudget {
            max_parallel: 1,
            call_timeout_ms: 5_000,
            total_timeout_ms: 25,
            ..ResearchBudget::default()
        };
        let coordinator = ResearchCoordinator::new(budget).expect("coordinator");
        let session = coordinator
            .run("run-queued-timeout", 1_000, input(), agents)
            .await
            .expect("session");
        assert!(!session.complete);
        assert_eq!(session.unknown_cost_attempts, 1);
        assert_eq!(
            session
                .outcomes
                .iter()
                .filter(|outcome| outcome.cost_unknown)
                .count(),
            1,
        );
        assert_eq!(dropped.load(Ordering::SeqCst), 1);
        assert!(session.outcomes.iter().skip(1).all(|outcome| {
            outcome.failure == Some(AgentFailure::CancelledBySessionTimeout)
                && !outcome.cost_unknown
        }));
    }

    #[tokio::test]
    async fn provider_transport_failure_marks_cost_as_unknown() {
        struct FailingProvider;
        impl ModelProvider for FailingProvider {
            fn provider_id(&self) -> &'static str {
                "failing"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                Box::pin(async { Err(ProviderError::Transport) })
            }
        }
        let agents = vec![(
            spec(SpecialistRole::Technical),
            Arc::new(FailingProvider) as Arc<dyn ModelProvider>,
        )];
        let coordinator = ResearchCoordinator::new(ResearchBudget::default()).expect("coordinator");
        let session = coordinator
            .run("run-transport-failure", 1_000, input(), agents)
            .await
            .expect("session");
        assert!(!session.complete);
        assert_eq!(session.unknown_cost_attempts, 1);
        assert_eq!(
            session.outcomes[0].failure,
            Some(AgentFailure::ProviderUnavailable)
        );
        assert!(session.outcomes[0].cost_unknown);
        assert_eq!(session.summary.stance, SummaryStance::InsufficientEvidence);
    }

    #[tokio::test]
    async fn gemini_incomplete_status_is_provider_incomplete_and_usage_is_retained() {
        struct IncompleteProvider;
        impl ModelProvider for IncompleteProvider {
            fn provider_id(&self) -> &'static str {
                "gemini-incomplete"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                Box::pin(async {
                    Ok(ProviderResponse {
                        content: "{\"partial\":true}".to_owned(),
                        usage: ProviderUsage {
                            input_tokens: 120,
                            output_tokens: 256,
                        },
                        provider_status: "incomplete".to_owned(),
                        finish_reason: None,
                        tool_calls_returned: false,
                        unsupported_content_returned: false,
                        provider_reported_model_id: Some("gemini-flash-latest".to_owned()),
                    })
                })
            }
        }
        let agents = vec![(
            spec(SpecialistRole::Technical),
            Arc::new(IncompleteProvider) as Arc<dyn ModelProvider>,
        )];
        let coordinator = ResearchCoordinator::new(ResearchBudget::default()).expect("coordinator");
        let session = coordinator
            .run("run-incomplete", 1_000, input(), agents)
            .await
            .expect("session");
        let outcome = &session.outcomes[0];
        assert!(!session.complete);
        assert_eq!(outcome.failure, Some(AgentFailure::ProviderIncomplete));
        assert!(!outcome.cost_unknown);
        let record = outcome.run.as_ref().expect("usage record");
        assert_eq!(record.provider_status, "incomplete");
        assert_eq!(record.usage.output_tokens, 256);
        assert!(record.estimated_cost_micro_usd > 0);
    }

    #[tokio::test]
    async fn token_truncated_response_is_incomplete_and_keeps_finish_provenance() {
        struct TruncatedProvider;
        impl ModelProvider for TruncatedProvider {
            fn provider_id(&self) -> &'static str {
                "truncated"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                Box::pin(async {
                    Ok(ProviderResponse {
                        content: r#"{"schema_version":"research-analysis-v1"}"#.to_owned(),
                        usage: ProviderUsage {
                            input_tokens: 100,
                            output_tokens: 256,
                        },
                        provider_status: "completed".to_owned(),
                        finish_reason: Some("length".to_owned()),
                        tool_calls_returned: false,
                        unsupported_content_returned: false,
                        provider_reported_model_id: Some("fixture-truncated".to_owned()),
                    })
                })
            }
        }
        let agents = vec![(
            spec(SpecialistRole::Technical),
            Arc::new(TruncatedProvider) as Arc<dyn ModelProvider>,
        )];
        let coordinator = ResearchCoordinator::new(ResearchBudget::default()).expect("coordinator");
        let session = coordinator
            .run("run-truncated", 1_000, input(), agents)
            .await
            .expect("session");
        let outcome = &session.outcomes[0];
        assert!(!session.complete);
        assert_eq!(
            outcome.failure,
            Some(AgentFailure::OutputTokenLimitExceeded)
        );
        assert!(!outcome.cost_unknown);
        let record = outcome.run.as_ref().expect("attempt record");
        assert_eq!(record.provider_finish_reason.as_deref(), Some("length"));
        assert_eq!(
            record.provider_reported_model_id.as_deref(),
            Some("fixture-truncated")
        );
    }

    #[tokio::test]
    async fn incomplete_provider_results_never_create_a_consensus() {
        struct InvalidProvider;
        impl ModelProvider for InvalidProvider {
            fn provider_id(&self) -> &'static str {
                "invalid"
            }
            fn complete<'a>(
                &'a self,
                _request: ProviderRequest,
            ) -> BoxFuture<'a, Result<ProviderResponse, ProviderError>> {
                Box::pin(async {
                    Ok(ProviderResponse {
                        content: r#"{"approve_order":true}"#.to_owned(),
                        usage: ProviderUsage {
                            input_tokens: 20,
                            output_tokens: 5,
                        },
                        provider_status: "completed".to_owned(),
                        finish_reason: None,
                        tool_calls_returned: false,
                        unsupported_content_returned: false,
                        provider_reported_model_id: None,
                    })
                })
            }
        }
        let agents = vec![(
            spec(SpecialistRole::Technical),
            Arc::new(InvalidProvider) as Arc<dyn ModelProvider>,
        )];
        let coordinator = ResearchCoordinator::new(ResearchBudget::default()).expect("coordinator");
        let session = coordinator
            .run("run-3", 1_000, input(), agents)
            .await
            .expect("session");
        assert!(!session.complete);
        assert_eq!(session.summary.stance, SummaryStance::InsufficientEvidence);
        assert!(session.outcomes[0].analysis.is_none());
        assert_eq!(
            session.outcomes[0].failure,
            Some(crate::AgentFailure::InvalidSchema)
        );
    }
}
