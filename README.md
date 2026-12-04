# Kraken AI Trading Desk

A local-first, Rust-based cryptocurrency research and paper-trading workstation built around the official Kraken CLI and a coordinated team of specialist AI research agents.

**Project status:** Milestone 0 foundation scaffold on branch feat/milestone-0-foundation. Runtime trading features have not been implemented.

## Start here

- [Detailed project plan](PROJECT_PLAN.md) — product scope, architecture, agents, Kraken integration, risk model, backtesting, security, roadmap, and acceptance gates.
- [Architecture baseline](docs/ARCHITECTURE.md) — current crate responsibilities and dependency direction.
- [Security boundaries](docs/SECURITY.md) — capability matrix and mandatory safety invariants.
- [Implementation TODO](TODO.md) — milestone queue and current validation status.
- [Agent instructions](AGENTS.md) — rules for contributors and coding agents.

## Foundation workspace

- trading-domain — decimal-safe primitives and typed research/risk/paper-order contracts.
- desk-cli — initial local operator commands: help, version, mode, doctor.

No exchange, model, database, API, dashboard, or execution adapter is present in this milestone.

## Safety-first defaults

- Research-only startup mode.
- Kraken spot-market scope.
- No live order placement, withdrawals, leverage, or derivatives.
- AI agents are not execution authorities.
- Deterministic Rust code owns risk decisions and paper-order authorization.
- Future Kraken integration must use a narrow command allow-list and explicitly verified paper workspaces.
- Local-only dashboard/API binding is the default.

## Local development

Install current stable Rust with rustup. The repository toolchain file requests rustfmt and Clippy.

- cargo fmt --all -- --check
- cargo clippy --workspace --all-targets -- -D warnings
- cargo test --workspace
- scripts/ci.sh

Optional just recipes are listed with just --list.

## Design references

- [Official Kraken CLI](https://github.com/krakenfx/kraken-cli)
- [Kraken CLI agent integration guide](https://github.com/krakenfx/kraken-cli/blob/main/AGENTS.md)
- [Crypto Trading Desk multi-agent reference](https://github.com/hugoguerrap/crypto-claude-desk)

Upstream interfaces can change. Verify current command contracts, release notes, and security guidance before implementing an adapter.
