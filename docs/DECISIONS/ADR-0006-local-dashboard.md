# ADR-0006: Local React/TypeScript dashboard client

- Status: Accepted
- Date: 2026-12-04
- Milestone: 0

## Context

The operator needs a browser dashboard for market state, candidates, simulated positions, experiments, agent reports, risk status, and audit history. Options considered were a Rust-native UI (for example a TUI or server-rendered HTML), an embedded webview, and a separate React/TypeScript single-page application served from a local Rust API.

The dashboard is a view layer over a local Rust API; it never owns financial state or risk decisions, so its implementation should stay replaceable without touching domain code.

## Decision

The dashboard is a React + TypeScript + Vite client of the local Rust API:

- The Rust API is the only source of truth; the client stores no authoritative state.
- Services bind to 127.0.0.1 by default; no public exposure is configured.
- State-changing endpoints require local-session authorization plus origin/CSRF protection and input validation.
- The client never receives credentials, and the dashboard exposes no terminal, shell, or arbitrary command execution.
- Incremental updates use WebSocket or server-sent events with bounded payloads.
- The dashboard is not part of Milestone 0; it is introduced when the local API has real views to serve.

## Consequences

Positive:
- UI changes stay isolated from domain and risk logic.
- A rich component ecosystem without growing the Rust dependency surface.
- Loopback binding and session authorization are design constraints from the start.

Trade-offs:
- A second toolchain (Node) is required for dashboard development.
- Two build artifacts (Rust API, client bundle) must be packaged and versioned together.
- API contracts become a compatibility surface that must be versioned and tested.

## Revisit when

A requirement cannot be met by a loopback web client, or the client begins duplicating domain logic (which would be rejected instead).