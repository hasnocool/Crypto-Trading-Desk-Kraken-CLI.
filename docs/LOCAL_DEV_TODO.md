# Local Rust Development TODO (archived)

> **Status: completed 2026-12-04.** Milestones 0-5 were validated locally on
> rustc/cargo 1.100.1 (Linux x86_64-unknown-linux-gnu); every stacked branch
> passes `scripts/ci.sh` (formatting, Clippy `-D warnings`, workspace tests) and
> the milestone branches were merged into `main`. This file is kept as the
> historical task queue; `TODO.md` at the repository root remains the milestone
> status source of truth.

# Local Rust Development TODO

**Purpose:** Give the local Rust development agent a deterministic, evidence-driven checklist for validating and finishing the current implementation before starting another milestone.

**Repository:** `hasnocool/Crypto-Trading-Desk-Kraken-CLI.`  
**Primary working branch:** `feat/milestone-5-paper-portfolio-risk`  
**Current Milestone 5 PR:** [Draft PR #6](https://github.com/hasnocool/Crypto-Trading-Desk-Kraken-CLI./pull/6)  
**Milestone 5 starting commit:** `d8b795330029a102de6674a40c2cd68456045179`  
**Base chain:** Milestone 5 is stacked on `feat/milestone-4-specialist-research-agents`; PR #6 currently targets that branch.  
**Current known limitation:** The feature branch's `Cargo.lock` does not yet include `trading-paper`. A Rust-enabled host must regenerate and commit it. Earlier milestones are also not considered verified.

> This file is on `main` as the local agent's task queue. Do not implement the feature directly on `main`. Fetch the working branch and continue there. Do not merge PR #6 or change its base as part of this task.

---

## 0. Required agent behavior

- Read `AGENTS.md`, `PROJECT_PLAN.md`, `TODO.md`, `docs/SECURITY.md`, `docs/ARCHITECTURE.md`, `docs/PAPER_TRADING.md`, and ADR-0005 before editing.
- Treat this file as the local execution checklist and the feature branch's `TODO.md` as the milestone status source of truth. Keep both accurate.
- Inspect actual source and tests before changing code. Preserve existing behavior unless a test or audit demonstrates a defect.
- Work in small, reviewable commits on `feat/milestone-5-paper-portfolio-risk`. Push commits to that branch and update the existing PR #6.
- Do not force-push, rewrite history, merge to `main`, or silently change PR base.
- Do not claim a command passed unless it completed successfully. Record exact command, toolchain version, OS/architecture, result, and any skipped checks.
- If the environment lacks a required tool, report it and stop that gate; do not substitute static inspection and label it a passing build.
- Never add exchange credentials, authenticated Kraken routes, live order placement, withdrawal, leverage, margin, derivatives, or real-money execution.
- AI/research agents must never authorize, create, modify, or execute paper orders. Only deterministic Rust risk code may issue the paper authorization capability.
- Keep runtime I/O async, bounded, cancellable, and non-blocking. Keep financial state in exact Decimal/fixed-point arithmetic; no floating-point financial calculations.

## 1. Establish the local environment

- [ ] Confirm clean checkout and record `git status --short --branch`.
- [ ] Fetch origin and inspect branch graph; verify the working branch is based on the expected Milestone 4 head and contains the Milestone 5 implementation.
- [ ] Check out `feat/milestone-5-paper-portfolio-risk`; do not work on `main`.
- [ ] Read `rust-toolchain.toml`; install/select its stable toolchain and the requested `rustfmt` and `clippy` components.
- [ ] Record `rustc -Vv`, `cargo -V`, `rustfmt --version`, OS and architecture.
- [ ] Run `cargo metadata --no-deps --format-version 1` and inspect workspace members/default-members, package MSRV, features and dependency direction.
- [ ] Inspect `Cargo.toml`, `Cargo.lock`, and all workspace manifests for version/MSRV conflicts, duplicate dependencies, unused dependencies and unexpected features.
- [ ] Confirm no credentials or proprietary retail/account data are present in the working tree, fixtures, logs or commits.

**Gate:** Do not proceed to a claimed validation run until the pinned toolchain is installed and the repository state is understood.

## 2. Refresh and verify dependency lockfile

- [ ] Regenerate `Cargo.lock` using the workspace's declared dependency constraints and installed stable Cargo.
- [ ] Review the lockfile diff; do not blindly accept unrelated dependency upgrades.
- [ ] Confirm the `trading-paper` package and its direct/transitive dependencies are represented.
- [ ] Check every resolved dependency's declared Rust version against the workspace MSRV/toolchain policy.
- [ ] Run `cargo metadata --locked --format-version 1` to prove the lockfile is consistent.
- [ ] Commit the lockfile update separately with a conventional commit message.

**Gate:** A clean `cargo metadata --locked` must succeed before build/test gates.

## 3. Format, compile and lint the complete workspace

Run each command and retain its full output/log:

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo check --workspace --all-targets --locked`
- [ ] `cargo test --workspace --all-targets --locked`
- [ ] `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- [ ] Run `scripts/ci.sh` if it exists and document its exact behavior/results.
- [ ] Fix warnings/errors in the owning crate; do not suppress lints broadly or weaken workspace lint policy.
- [ ] Re-run all four primary commands after the final source change.

Do not use `--all-features` if a feature is intentionally unsupported in the local environment; explain and run the documented supported feature set instead. Do not mark a gate complete on a partial run.

## 4. Audit Milestone 5 risk and authorization boundary

Review `crates/trading-paper/src/risk.rs`, `ledger.rs`, and `executor.rs` against the documented contract.

- [ ] Verify only deterministic `RiskEngine` code can construct `PaperRiskAuthorization`; external callers cannot forge it.
- [ ] Verify ledger entry submission requires the capability, and validates the exact candidate/order tuple (candidate identity, instrument, side, limit, stop, target, expiry and snapshot identity).
- [ ] Verify invalid, stale, future-dated, mismatched or non-valid snapshots fail closed.
- [ ] Verify timestamp arithmetic is overflow-safe and all calculations use checked Decimal operations.
- [ ] Verify position sizing never rounds quantity/notional upward beyond per-trade risk, aggregate open risk, asset exposure or available cash.
- [ ] Verify pending entry orders reserve cash and fees; reservations cannot be double-spent.
- [ ] Verify daily drawdown, open risk, concurrent positions, minimum notional, quote spread and snapshot-age gates at exact boundaries.
- [ ] Verify pause blocks new entries; kill is latched, blocks new entries, and cannot be cleared by resume.
- [ ] Verify protective exits remain possible while paused/killed, subject to the explicitly documented rules.
- [ ] Verify idempotent duplicate submission returns the original order only for an identical request; conflicting reuse rejects.
- [ ] Verify buy/sell price rounding is adverse and consistent with tick size, spread and slippage assumptions.
- [ ] Verify actual simulated buy debit (notional + fee) cannot exceed cash.
- [ ] Verify stop-loss priority when stop and target are both crossed; stop invalidates/supersedes resting target exits.
- [ ] Verify gap-through-stop behavior cancels unfilled entry remainder and cannot open an invalid position.
- [ ] Verify sell exits are processed before new buys when simulated liquidity is constrained.
- [ ] Verify partial fills, fee allocation, average fill price, remaining quantity, realized P&L and position close accounting reconcile exactly.
- [ ] Verify order and event lifecycle invariants are enforced both during mutation and replay.

Add/fix tests for every discovered edge case. A passing unit test suite alone is not proof of every invariant; identify remaining untested cases.

## 5. Audit event ledger and recovery

Review `ledger.rs`, `journal.rs`, and `session.rs`.

- [ ] Verify event schema version, strict unknown-field rejection, contiguous sequence numbers and invalid-event rejection.
- [ ] Verify exact Decimal values serialize as canonical strings and round-trip without precision loss.
- [ ] Verify replay rejects malformed order transitions, invalid fills, impossible balances and inconsistent positions.
- [ ] Verify event records are sufficient to reconstruct cash, fees, positions, orders, pause/kill state, daily baseline and P&L.
- [ ] Verify journal load is size-bounded and handles malformed UTF-8/JSON/oversized files safely.
- [ ] Verify writes use unique or safely coordinated temporary files, flush/sync, and atomic replacement semantics appropriate to supported platforms.
- [ ] Verify async file I/O never blocks Tokio executor threads.
- [ ] Verify concurrent operations through cloned stores are serialized; document that independent processes/stores are not coordinated.
- [ ] Verify a persistence failure latches the session read-only and no later mutation can be reported successful.
- [ ] Verify recovery after restart restores the exact state and kill switch.
- [ ] Add tests for crash/restart, interrupted writes, disk-full/permission failures, malformed/truncated journal, max-size boundary, and concurrent duplicate submissions.
- [ ] Document filesystem/platform assumptions and limitations; do not describe the JSONL journal as a transactional database or tamper-evident log.

## 6. Add missing high-value tests

- [ ] Property-based tests for risk caps, affordability, quantity/tick rounding, fee bounds and cash conservation.
- [ ] Property-based tests for ledger replay equivalence: replay(events) equals the state after the corresponding valid event sequence.
- [ ] Property-based tests for P&L/fee reconciliation across partial entries and exits.
- [ ] Boundary tests at exactly max snapshot age, max spread, daily loss stop, max positions, max open risk, asset exposure and minimum notional.
- [ ] Concurrency tests proving identical duplicate candidate submissions cannot create duplicate paper orders.
- [ ] Persistence tests proving failed writes never produce a false success and latch further mutations.
- [ ] End-to-end tests: candidate -> risk review -> authorized entry -> partial/full fill -> stop/target/manual exit -> restart/replay.
- [ ] Tests proving agents/research output cannot bypass or fabricate paper authorization.
- [ ] CLI integration tests for `desk paper init/status/pause/resume/kill`, invalid arguments, existing journals, persistence failures and latched kill behavior.

Use deterministic fixtures. Do not call synthetic tests retail/exchange validation or imply paper fills are actual Kraken fills.

## 7. CLI and documentation consistency

- [ ] Review paper CLI argument parsing, error messages, exit codes, output stability and path handling.
- [ ] Verify `status` does not mutate state and reports mode/kill/pause/cash/positions/orders clearly.
- [ ] Verify `init` cannot overwrite an existing journal.
- [ ] Verify `resume` cannot clear a latched kill switch.
- [ ] Verify no paper CLI command can invoke authenticated Kraken routes or live execution.
- [ ] Align `README.md`, `TODO.md`, `PROJECT_PLAN.md`, `AGENTS.md`, `docs/SECURITY.md`, `docs/ARCHITECTURE.md`, and `docs/PAPER_TRADING.md` with the code that actually exists.
- [ ] Clearly separate implemented, tested, unverified, deferred and not implemented.
- [ ] Do not claim the portfolio/risk dashboard or API exists unless implemented and tested.

## 8. Security and dependency review

- [ ] Search the complete diff for secrets, tokens, keys, account identifiers and accidental sensitive logs.
- [ ] Confirm `trading-paper` has no Kraken client dependency and no private endpoint capability.
- [ ] Confirm public market data remains unauthenticated.
- [ ] Review dependency additions and features; justify each in code/docs or remove it.
- [ ] Run available dependency/license/security audit tools; record versions and limitations.
- [ ] Review path handling and symlink/temp-file behavior in journal persistence.
- [ ] Review resource bounds for journal bytes, event counts, input strings, order counts and arithmetic loops.
- [ ] Confirm no unsafe code, shell execution, blocking I/O, unbounded task spawning or unbounded queues were introduced.

## 9. Re-verify earlier milestones

Milestones 1–4 are still unverified. After Milestone 5 builds, run the complete workspace tests and add focused evidence where required:

- [ ] M1: Kraken public REST/WebSocket parsing, timeouts, rate limits, reconnect/resubscribe and source-vs-receive timestamp behavior. Do not use authenticated routes.
- [ ] M2: Decimal arithmetic/rounding, indicator formula and edge cases, deterministic strategy output and completed-candle alignment.
- [ ] M3: frozen dataset hash, malformed/gapped OHLCV rejection, no look-ahead, next-bar entry, costs, partial fills, stop-first ambiguity and deterministic replay.
- [ ] M4: provider request/response contract tests, tool-call rejection, no-proxy/redirect policy, key redaction, cancellation/timeouts, budget/cost accounting and frozen evaluation label isolation.
- [ ] Separate local fixture/test evidence from real public Kraken endpoint verification. Only perform network checks when explicitly configured and safe.

## 10. Milestone 5 completion gate

Milestone 5 may be marked **implemented and locally verified** only when:

- [ ] All required formatting, check, test and Clippy commands pass on the recorded Rust toolchain.
- [ ] Cargo.lock is current and `--locked` checks pass.
- [ ] Risk authorization and portfolio invariants are covered by unit/property/integration tests.
- [ ] Recovery, concurrency and persistence-failure behavior are tested.
- [ ] CLI behavior is covered and documented.
- [ ] Security/architecture docs accurately describe the actual code.
- [ ] The final commit is pushed to `feat/milestone-5-paper-portfolio-risk`.
- [ ] PR #6 reflects the tested branch head and remains a draft until reviewed.
- [ ] Feature-branch TODO and this main-branch TODO record exact evidence and any outstanding limitations.

Do not start Milestone 6 merely because source files exist or compilation succeeds. Milestone 6 is the separately reviewed Kraken paper-workspace adapter and requires fresh verification of the official CLI contract, paper-workspace identity checks, command allow-list tests, and proof of no live fallback.

## 11. Final agent report

At completion, append a concise report to the feature branch's `TODO.md` containing:

- Commit SHA and PR URL/head SHA.
- Rust toolchain, Cargo version, OS and architecture.
- Exact commands run and pass/fail results.
- Test counts and important added regression/property tests.
- Cargo.lock status.
- Security/dependency review results.
- Any skipped tests, network checks, platform limitations or unresolved defects.
- Explicit statement that no live trading/private Kraken route was added.

Never report an unrun command as passing. If any critical gate fails, leave Milestone 5 unverified and explain the blocker.
