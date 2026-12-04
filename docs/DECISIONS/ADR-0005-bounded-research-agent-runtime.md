# ADR-0005: Bounded, snapshot-scoped AI research agents

- Status: Accepted for Milestone 4 implementation scaffold; verification pending
- Date: 2026-12-04
- Milestone: 4

## Context

Specialist model outputs can help interpret a shared snapshot, challenge a strategy thesis and explain missing evidence. They are also non-deterministic, can be prompt-injected by external content, may return malformed structured output, can time out after incurring cost, and must not gain authority over deterministic risk or execution code.

## Decision

1. Add a separate \`trading-agents\` crate; the domain, strategy, backtest and public Kraken adapter remain independent of LLM provider SDKs.
2. Require callers to construct a validated \`ResearchInput\` tied to one immutable snapshot ID, exact forecast horizon and a non-empty evidence allow-list. Evidence IDs must be unique; each source, timestamp and summary is explicit and bounded; future-dated, control-character, oversized and duplicate evidence is rejected.
3. Define a provider-neutral async \`ModelProvider\` trait and current adapters for Gemini Interactions and local llama.cpp OpenAI-compatible chat completions.
4. Declare no tools or function definitions, set Gemini `generation_config.tool_choice=none`, reject any returned tool/function call, and do not expose shell, filesystem, network-fetch or exchange MCP capabilities to agents.
5. Use Gemini Interactions with `store=false`; this disables server-side Interaction history for these requests. The adapter is stateless and never chains interactions. It does not imply that provider-side abuse monitoring or all other retention policies are disabled.
6. Restrict the llama.cpp adapter to loopback hosts; disable redirects and proxy environment routing. Send the Gemini key only in its dedicated header, redact it from debug output, and keep it outside agent inputs and logs.
7. Require strict versioned JSON output with exact keys, snapshot identity, the exact requested forecast horizon, typed stance, bounded confidence and evidence references that must exist in the input. Provider-side schema enforcement supplements, but never replaces, local validation. The Gemini-facing schema omits array-count and string-length bounds to reduce constrained-decoding state-space; current Gemini docs support min/maxItems but note that these bounds increase state complexity, and min/maxLength are not enforced. Rust maintains all hard limits locally.
8. Orchestrate through bounded asynchronous streams, explicit per-call and overall deadlines, cancellation by dropping outstanding futures, preflight token/cost reservations, response-size limits, and exact equality between the coordinator as-of timestamp and the input snapshot timestamp.
9. Accept only Gemini Interaction status `completed`; map all non-completed statuses to incomplete research, and classify output truncation specifically only when an explicit finish reason indicates it. Retain reported usage on non-completed responses whenever available. Record provider, requested/reported model ID, prompt version, snapshot/as-of timestamp, status, finish reason, latency, reported usage, estimated cost, tool-use attempts and unknown-cost failures. Unknown billable attempts are not counted as zero; futures cancelled before dispatch are not classified as potentially billable.
10. Summarize specialist disagreement only as descriptive research. Missing, invalid, stale, mismatched-horizon, truncated or timed-out reports yield incomplete research and cannot authorize any candidate or order.
11. Evaluate on frozen chronological inputs whose future-return labels remain outside model prompts. Store dataset hashes, model/prompt versions, budget configuration, token usage, estimated/unknown cost and per-role accuracy/coverage/confidence calibration.
12. Leave persistence, UI/report visualizations, news ingestion, agent memory and tool use for later milestones; do not add abstractions without a current consumer.
13. Retain the evaluator's `EvaluationConfig` and the coordinator budget in each evaluation result, rather than storing these limits only in the evaluation hash.

## Consequences

Positive:
- Specialist research can be provider-swapped without changing deterministic trading code.
- Agents receive only evidence explicitly selected by the application.
- Strict snapshot/evidence validation makes provenance mismatches detectable.
- Bounded concurrency and worst-case budget reservations limit runaway calls.
- Failures and unknown spend are visible and cannot become a false consensus.
- Frozen evaluation cases allow model/prompt comparisons without leaking future labels.

Trade-offs:
- The caller must provide current provider pricing and prompt/model versions.
- The UTF-8-byte preflight is conservative and can reject prompts that a tokenizer would fit.
- Gemini Interactions can echo an alias without disclosing the exact resolved backend revision.
- Accuracy metrics from a frozen evaluation set do not prove future performance, calibration stability or profitability.
- No persistent store or interactive review dashboard exists yet.

## Security invariants

- Agents never see Kraken API credentials or authenticated account/order routes.
- Agent outputs are not candidates, risk decisions or paper-order approvals.
- No model tool calls are executed, even if a provider returns them.
- Prompt text is not the security boundary; Rust-side capability boundaries and local response validation are.
- A failed, incomplete or over-budget run is never represented as a successful consensus.

## Revisit when

The project considers a separate model tool framework, durable experiment store, hosted provider, agent memory, or any agent-assisted paper-order workflow. Each requires an explicit capability review. Live execution is not covered by this ADR.
