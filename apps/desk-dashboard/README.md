# Desk Dashboard

Local read-only dashboard for the Kraken AI Trading Desk. It is a React +
TypeScript + Vite client of the local Rust API (see `docs/DECISIONS/ADR-0006`
and `ADR-0009`) and renders only simulated paper-trading state.

## Run

1. Start the API against an existing paper journal:

   ```sh
   cargo run -p desk-cli -- paper init ./journal.jsonl 10000
   cargo run -p desk-cli -- serve ./journal.jsonl
   ```

2. Start the dashboard (the dev server proxies `/api` and `/health` to
   `127.0.0.1:8488`):

   ```sh
   npm install
   npm run dev
   ```

3. Build a static bundle for local use:

   ```sh
   npm run build
   ```

## Safety

- The API binds loopback only; wider binds are rejected by the server.
- The surface is read-only. Operator controls (pause/resume/kill) arrive with
  the local-session authorization work described in `docs/SECURITY.md`.
- No credentials are read, stored, or displayed by this client.
