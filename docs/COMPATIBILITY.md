# Version compatibility policy

This policy is a Milestone 0 deliverable from PROJECT_PLAN.md §17. It governs the two external contracts that can change under us: the Kraken CLI and model provider APIs.

## General rules

- Upstream projects evolve independently. Never assume a command, flag, JSON field, error category, feature, or model name is permanent.
- Before implementing or upgrading any upstream integration, check its current README, agent guide, command schemas, release notes, and license.
- Compatibility is verified with tests, not with hope: contract tests run against a fake executable or recorded transport before an upgrade is accepted.
- Unknown or unverifiable upstream state fails closed. A mismatch stops the affected path; it never degrades into a permissive fallback.
- Every produced dataset, snapshot, backtest, paper run, and agent report records the exact adapter/provider name and version that produced it.

## Kraken CLI

- Integration goes exclusively through the allow-listed adapter described in ADR-0004.
- Supported versions are pinned as an explicit range (floor, ceiling). The floor is the oldest CLI release whose command and JSON contracts the adapter tests cover; the ceiling is the newest release verified with recorded fixtures.
- The adapter detects version drift at startup: it records the observed CLI version and refuses to operate when the version is outside the supported range.
- Before accepting a new CLI release: run adapter contract tests against a fake executable and recorded fixtures, diff the command and JSON contracts, and re-read the upstream agent guide and security guidance. Only then update the pinned range and record the verification in this file's verification log.
- Paper-workspace commands additionally verify the named workspace is in paper mode before every execution session; a missing workspace, invalid mode, or uncertain result stops execution. The adapter must never fall back from a paper command to a live command.
- The unrestricted Kraken MCP server is not exposed to agents at any supported version.

## Model providers

- Providers sit behind the provider-neutral interface described in ADR-0007.
- Each adapter records its supported API version range and the model identifiers it was tested against.
- Prompt versions are explicit artifacts. A prompt-plus-model combination is treated as a compatibility pair: changing either invalidates prior provenance claims until re-tested.
- Refusals, rate limits, truncated or malformed structured output, and schema mismatch fail closed for that agent run; they are never coerced into an answer or an approval.
- Cost and latency budgets are per-run configuration, enforced by the orchestrator, and recorded with the run.

## Verification log

Record here, per upgrade, the verified version, date, and evidence (for example, "contract tests + fixtures pass"). Do not claim a version is supported without recorded evidence.

| Date | Integration | Verified version | Evidence |
|---|---|---|---|
| 2026-12-04 | Kraken CLI | 0.5.1 | Paper adapter contract verified end-to-end against the installed CLI: `workspace create --mode paper` (name, capital, fee_rate, slippage_rate), `paper buy/sell` market and limit receipts, `paper orders`, `paper cancel`, `paper history`, `workspace status`, `paper balance` (string amounts). Verified on Linux x86_64-unknown-linux-gnu; responses carry `"mode":"paper"`; errors exit 1 with a stable `error` category, usage errors exit 2. `kraken-paper` tests run against a fake executable with recorded fixtures. |
| _pending_ | Model providers | _not yet pinned_ | Adapters do not exist before Milestone 4 |