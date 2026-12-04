#![forbid(unsafe_code)]

//! Provider-neutral, bounded specialist research orchestration.
//!
//! Agents receive immutable, purpose-limited evidence and can return research
//! analysis only. No tool execution, order authorization, risk-limit mutation,
//! exchange credentials or trading capabilities are exposed by this crate.

mod contracts;
mod coordinator;
mod evaluation;
mod prompt;
mod providers;

pub use contracts::{
    AgentAnalysis, AgentFailure, AgentOutcome, AgentOutputError, AgentRunRecord, AgentSpec,
    AgentStance, EvidenceItem, EvidenceReference, InputError, ModelPricing, ResearchBudget,
    ResearchInput, ResearchSession, ResearchSummary, SpecialistRole, SummaryStance,
    parse_agent_analysis, response_json_schema,
};
pub use coordinator::{CoordinatorError, ResearchCoordinator};
pub use evaluation::{
    AgentScorecard, EvaluationConfig, EvaluationError, FrozenResearchManifest, FrozenResearchSet,
    LabeledResearchCase, MAX_FROZEN_RESEARCH_CASES, ResearchEvaluation,
    evaluate_frozen_research_set,
};
pub use providers::{
    GeminiProvider, LlamaCppProvider, ModelProvider, ProviderError, ProviderRequest,
    ProviderResponse, ProviderUsage,
};
