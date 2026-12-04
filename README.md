# Kraken AI Trading Desk

A local-first, Rust-based cryptocurrency research and paper-trading workstation built around the official Kraken CLI and a coordinated team of specialist AI research agents.

**Project status:** Planning baseline only. The repository does not yet contain a trading implementation.

## Start here

- [Detailed project plan](PROJECT_PLAN.md) — product scope, architecture, AI agent responsibilities, Kraken integration, risk model, backtesting, security, roadmap, and acceptance gates.

## Safety-first defaults

- Research and paper trading only.
- Kraken spot markets only.
- No live order placement, withdrawals, leverage, or derivatives.
- AI agents produce evidence-backed research and candidate proposals; deterministic Rust code controls risk and simulated execution.
- Kraken integration is restricted to public market data and explicitly verified paper-workspace operations.
- Local-first dashboard and persistence; no third-party service is required to store exchange credentials because the initial modes need none.

## Design references

- [Official Kraken CLI](https://github.com/krakenfx/kraken-cli)
- [Kraken CLI agent integration guide](https://github.com/krakenfx/kraken-cli/blob/main/AGENTS.md)
- [Crypto Trading Desk multi-agent reference](https://github.com/hugoguerrap/crypto-claude-desk)

The project uses these repositories as integration and design references. Upstream interfaces can change; their current command contracts and security guidance must be verified before implementation.

## Current milestone

**Milestone 0 — Project foundation and contracts.**

No implementation, profitability, test-pass, or live-trading claims are being made yet. See the project plan for the milestone exit criteria.
