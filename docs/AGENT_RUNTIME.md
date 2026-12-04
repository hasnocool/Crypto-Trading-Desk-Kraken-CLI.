# Specialist research agents — Milestone 4

## Scope

The \`trading-agents\` crate is a provider-neutral, asynchronous, research-only specialist orchestration layer. It accepts a typed, immutable \`ResearchInput\` and returns typed assessments tied to the exact snapshot ID and supplied evidence IDs.

The current specialist roles are:

- \`market_regime\`: broad regime and volatility context.
- \`technical\`: technical indicators and completed-candle structure.
- \`microstructure\`: spread, depth, liquidity and execution-quality evidence.
- \`news_context\`: only news/context material already supplied by the application.
- \`strategy_critic\`: challenge a baseline thesis and identify missing evidence.
- \`risk_critic\`: identify observable risk factors; this role is not the deterministic risk engine.

This milestone does not create a scanning pipeline, news fetcher, database, dashboard, agent tool system or autonomous loop. The application prepares an evidence bundle and explicitly supplies the allowed specialist/provider bindings.

## Provider adapters

### Google Gemini

\`GeminiProvider\` uses the current Gemini Interactions API endpoint \`POST /v1beta/interactions\`, sends the API key in \`x-goog-api-key\`, requests JSON using a response schema, and declares no tools or function definitions, so no model tool can be invoked. The Gemini-facing schema omits array-count and string-length bounds to keep the constrained-decoding grammar smaller; Rust-side validation enforces every input/output limit. Current Gemini documentation supports `minItems` and `maxItems`, but notes that array bounds increase schema state-space complexity. `minLength` and `maxLength` are not enforced by the grammar engine and must be checked by the client.

The key is supplied to the provider constructor; it is not part of \`ResearchInput\`, prompts or \`AgentRunRecord\`. The request sets \`store: false\`, because Gemini stores Interactions by default and this adapter does not need server-side conversation history. The provider's \`Debug\` output redacts the key, redirects are disabled, and environment proxy routing is disabled for the provider client. Load the key through an OS secret manager or equivalent protected bootstrap; never put it in command arguments, source, repository config or logs.

Gemini Interactions may return the requested model alias without exposing the exact resolved model revision. The runtime records both requested and provider-reported model identifiers when available; the latter is not proof of a pinned backend build. Pin a concrete model ID where reproducibility and provider support allow it.

### Local llama.cpp

\`LlamaCppProvider\` uses the OpenAI-compatible \`/v1/chat/completions\` API with strict JSON-schema response formatting. It accepts loopback URLs only (\`localhost\`, \`127.0.0.1\`, or an IP loopback address), rejects URL credentials/query/fragment components, disables redirects and environment proxies, and bounds response size.

It does not accept arbitrary remote OpenAI-compatible endpoints in this milestone. This keeps local research content from being sent to an accidentally configured external server.

### Gemini Interaction status and step handling

The Interactions API returns a required interaction status. Only `completed` can proceed to output parsing. `incomplete` (including max-token truncation), `failed`, `cancelled`, `in_progress` and `requires_continuation` become incomplete research; `requires_action` and any tool step are rejected as tool use. Provider usage is retained whenever it is present, even for failed/incomplete responses or a billable response with no visible text step. Non-text model output is marked as a provider-protocol anomaly.

The request sets `generation_config.tool_choice = "none"` and declares no `tools` array. Tool/function calls are never executed.

## Research input contract

\`ResearchInput\` contains:

- Immutable \`snapshot_id\`.
- Canonical Kraken \`InstrumentId\`.
- UTC Unix-millisecond \`observed_at_ms\`.
- Exact requested \`horizon_minutes\` (1–10,080); each response must use this same horizon.
- Up to 128 typed \`EvidenceItem\` records, each with a unique \`evidence_id\`, source label, observation timestamp and bounded summary.

The input validator rejects future-dated evidence, duplicate IDs, empty evidence bundles, empty text, control characters, oversized items and oversized aggregate bytes. The prompt embeds evidence as untrusted quoted content. It does not grant the model network, shell, filesystem, exchange or arbitrary tool access.

Every agent output must reference the exact supplied snapshot, use the exact requested horizon and only cite evidence IDs present in the request. The coordinator also requires its `as_of_ms` argument to equal `ResearchInput.observed_at_ms`. Extra JSON properties are rejected. Confidence is an integer in basis points from 0 through 10,000; horizon is bounded and explicit. The strict application parser remains authoritative even when a provider accepts JSON Schema generation constraints. For Gemini, item-count and string-length hints are stripped from the provider-facing schema for compatibility; Rust enforces the hard limits locally.

## Orchestration, cancellation and budgets

\`ResearchCoordinator\` preflights unique roles, request count, estimated input size, output token reservations and worst-case token cost before dispatch. Input-size preflight uses UTF-8 bytes as a conservative upper bound for token count, including schema bytes; it is deliberately not an optimistic tokenizer estimate.

Specialists run through a bounded \`buffer_unordered\` stream. Each call and the overall session have deadlines. There are no detached tasks: dropping the timed-out stream drops outstanding provider futures. Network operations use async \`reqwest\`; no synchronous file or process I/O is performed by this crate. The coordinator tracks whether each task entered dispatch, so a future cancelled while still queued is not counted as a potentially billable request.

Default budget: six model calls, three concurrent calls, 48,000 total input tokens, 6,000 output tokens, 250,000 micro-USD worst-case estimate, 30-second per-call timeout and 45-second overall timeout. Callers can provide a stricter budget.

Every response with provider-reported usage is recorded, including invalid JSON and rejected tool-call attempts. A timeout or transport failure may have reached a billable provider without returning usage; the session reports \`unknown_cost_attempts\` separately. Unknown costs are not silently treated as zero. The preflight reservation still bounds the maximum planned request exposure.

## Output, disagreement and failure semantics

A valid assessment records role, schema version, snapshot ID, stance, confidence, the exact requested horizon, thesis, evidence references, risks and missing information. Provenance records provider, requested/reported model ID, prompt version, input snapshot, reference timestamp, monotonic latency, finish reason, token usage, estimated cost and tool-call status.

A specialist summary is descriptive aggregation only. Any missing, malformed, mismatched or timed-out output makes the session incomplete and its overall stance \`insufficient_evidence\`. A budget overrun also fails closed. A bullish/bearish split is exposed as disagreement; no majority or confidence value can approve a candidate.

Agents cannot:
- Create or modify a \`TradeCandidate\` in this milestone.
- Approve, reject or authorize a paper/live order.
- Change strategy, risk or portfolio configuration.
- Access Kraken credentials, account APIs, orders, withdrawals or unrestricted Kraken MCP tools.
- Invoke tools, shell commands, filesystem operations or external research fetches.

The deterministic strategy and risk layers remain separate. An agent's output is a research note, not a command.

## Frozen historical evaluation

\`FrozenResearchSet\` stores point-in-time research inputs separately from future-return labels and calculates a versioned SHA-256 manifest. A specialist only receives the input snapshot/evidence; the future-return label and evaluation horizon are held by the evaluator and are never placed in the model request.

\`evaluate_frozen_research_set\` evaluates each case chronologically and scores each role using:
- Directional accuracy in basis points.
- Coverage (valid predictions / cases).
- Mean self-reported confidence and its absolute gap from observed accuracy.
- A three-class confusion matrix (realized bullish/neutral/bearish rows, predicted bullish/neutral/bearish columns).
- Missing outputs, provider/model/prompt provenance, usage and estimated/unknown cost.

The evaluator reserves a whole-run token and cost budget before calling providers. Its evaluation ID hashes the evaluator limits, coordinator budget and provider/model/prompt configuration; the result retains both the exact evaluator `EvaluationConfig` and coordinator budget. It is a research harness, not a promotion gate by itself. Dataset construction must ensure that the forward-return label truly begins after the snapshot timestamp and uses the exact `ResearchInput.horizon_minutes`; this crate cannot independently validate the provenance of externally supplied labels.

## Minimal usage sketch

\`\`\`rust
use std::{sync::Arc, time::Duration};

use trading_agents::{
    AgentSpec, ModelPricing, ResearchBudget, ResearchCoordinator,
    ResearchInput, SpecialistRole, GeminiProvider, LlamaCppProvider,
    ModelProvider,
};

let coordinator = ResearchCoordinator::new(ResearchBudget::default())?;
let mut input: ResearchInput = build_input_from_validated_snapshot();
input.horizon_minutes = 60;

let gemini: Arc<dyn ModelProvider> = Arc::new(
    GeminiProvider::new(api_key_from_secret_store, Duration::from_secs(30))?
);
let local: Arc<dyn ModelProvider> = Arc::new(
    LlamaCppProvider::new("http://127.0.0.1:8080", Duration::from_secs(30))?
);

let spec = AgentSpec {
    role: SpecialistRole::Technical,
    model_id: "gemini-2.5-flash".to_owned(),
    prompt_version: "technical-v1".to_owned(),
    max_input_tokens: 8_000,
    max_output_tokens: 800,
    pricing: ModelPricing {
        input_micro_usd_per_million: 0,  // Set the currently contracted rate.
        output_micro_usd_per_million: 0, // Set the currently contracted rate.
    },
};

// The caller supplies a snapshot-scoped ResearchInput and only the provider
// bindings that it explicitly wants to run. Use a different spec/model for
// the local provider. Do not supply API credentials in ResearchInput.
let session = coordinator.run(
    "research-run-0001",
    input.observed_at_ms,
    input,
    vec![(spec, gemini)],
).await?;

assert!(session.research_only);
\`\`\`

The pricing values above are placeholders and must be set to the current provider contract before dispatch. Use \`LlamaCppProvider\` with a separately configured model ID when running the local backend. The sketch demonstrates the library boundary; no command-line agent runner is enabled by default.

## Validation status and remaining work

The crate contains deterministic fake-provider tests for strict schema/evidence validation, bounded concurrency, snapshot/as-of provenance, budget preflight, provider failures, prompt-injection handling, frozen dataset integrity and forward-label isolation. Unit-level fake HTTP tests cover Gemini and llama.cpp payloads, headers, status handling, response limits and redirects. None of these tests have been compiled or executed in this environment.

Before Milestone 4 is complete:
- Run workspace formatting, check, tests and Clippy on a Rust-enabled host; resolve all failures.
- Refresh \`Cargo.lock\`.
- Execute the fake HTTP contract tests using a Rust-enabled host and fix any request/response contract failures (done locally: wiremock-backed provider tests pass).
- Timeout/cancellation and reported/unknown-cost accounting tests exist and pass locally.
- Verify provider pricing, model identifiers, model retention/zero-data-retention settings and supported JSON schema behavior against the selected provider accounts.
- Review prompts and adversarial evidence fixtures; verify untrusted evidence cannot broaden capabilities.
- Add frozen, independently sourced evaluation cases with correct forward-label provenance, then review accuracy, coverage, confidence calibration and disagreement on out-of-sample windows.

No agent output is execution approval or evidence of profitability.


## Provider references

- Google Gemini [Interactions API](https://ai.google.dev/gemini-api/docs/interactions) — current recommended API; REST endpoint, request format and stateless \`store=false\` option.
- Google Gemini [Structured outputs](https://ai.google.dev/gemini-api/docs/structured-output) — JSON Schema response formatting, supported array constraints, and client-side validation requirements.
- [llama.cpp server](https://github.com/ggml-org/llama.cpp/tree/master/examples/server) — local OpenAI-compatible server interface; verify the installed server build and JSON-schema support before use.
