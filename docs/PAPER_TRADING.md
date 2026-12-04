# Local paper trading and risk engine

Milestone 5 adds a local simulated Spot portfolio. It has no Kraken private REST/WebSocket client, exchange credentials, account routes, live order-entry route or live execution mode. Kraken public data may supply snapshots, but the caller passes validated values into the paper engine.

A strategy candidate is a research proposal, not an order. The deterministic RiskEngine is the only component that can create the crate-private PaperRiskAuthorization capability required by the ledger. A hand-built domain RiskDecision or raw AuthorizedPaperOrder cannot be submitted to the ledger. LLM agents cannot create or approve orders.

## CLI

```text
desk paper init ./data/paper-ledger.jsonl 10000
desk paper status ./data/paper-ledger.jsonl
desk paper pause ./data/paper-ledger.jsonl operator pause
desk paper resume ./data/paper-ledger.jsonl
desk paper kill ./data/paper-ledger.jsonl emergency stop
```

The kill switch is latched: it blocks new entries and cancels unfilled entry remainders. It cannot be cleared by resume; create a new journal for a new session. Existing positions and protective/manual sells remain available.

The CLI exposes journal initialization, status, pause, resume and kill. Candidate submission and market-tick processing are Rust APIs on PaperSession/PaperBroker; scanner/service and dashboard are deferred.

## Risk model

Defaults are configurable examples, not recommendations or Kraken fee data: risk per trade 100 bps of equity; aggregate open risk 500 bps; daily loss stop 300 bps from UTC-day starting equity; single-asset notional 2,500 bps; four concurrent positions; commission 40 bps per side; adverse half-spread 10 bps per side; additional adverse slippage 10 bps per side; minimum order notional 5 quote units; maximum snapshot age 15 seconds; maximum quoted spread 100 bps.

The risk engine validates candidate/snapshot identity, instrument, timestamps, freshness, quote quality, spread, drawdown, position count, cash, pending order reservations, existing open risk and exposure. Checked Decimal arithmetic sizes the position to the smallest of per-trade risk, remaining aggregate risk, asset exposure and available cash after fees. Quantity rounds down; estimated fee reservations round up.

## Simulated order and fill model

- Long-only Spot entry limit buys from the exact risk-approved quantity.
- Idempotent candidate submission; conflicting reuse of a candidate key rejects.
- Fills require a fresh valid snapshot and caller-provided available base-quantity liquidity allowance.
- Simulated prices include adverse half-spread and slippage, rounded adversely to tick.
- Entry limit fills must be at or below the limit and above the candidate stop. A gap below stop cancels the unfilled entry.
- Partial fills consume only supplied liquidity and available cash plus fees.
- Stop-loss triggers market-style sells; take-profit triggers limit sells. Stop wins if both trigger and supersedes a resting take-profit.
- Protective/manual sells are submitted before new entries; fills themselves are applied in chronological event order, so an older resting entry buy can consume the same tick's liquidity before a newly triggered protective sell.
- Entry remainders are cancelled when a protective exit triggers.

This is simplified simulation. Liquidity is a cap, not queue evidence. It does not model hidden liquidity, matching priority, exact intrabar path, adverse selection or actual execution. Paper fills are not Kraken fills.

## Journal and recovery

The bounded JSONL journal stores schema-versioned events, contiguous sequence numbers and exact Decimal strings. Replay validates schema, event shape, sequence, order lifecycle, limit prices and portfolio invariants. PaperSession persists each mutation before returning success and latches the session read-only after persistence failure.

The journal has a 64 MiB limit. Writes use async filesystem operations, a temporary sibling file, flush/sync and atomic rename. Cloned stores share an async mutex. This is a single-writer-process contract only, not a multi-process database, transactional WAL or tamper-evident hash chain. Independent processes/stores are not coordinated.

## Verification gates

Source fixtures are included but no Rust build/test/Clippy run is claimed. Required before calling this milestone verified:
- Rust-enabled format, check, test and Clippy; refresh Cargo.lock.
- Property tests for cash conservation, risk caps, fee/tick rounding and P&L reconciliation.
- Concurrent duplicate submissions and crash/restart/disk-failure tests.
- End-to-end candidate, risk, order, fill, stop/target and recovery tests.
- Dashboard/API and persisted configuration.
