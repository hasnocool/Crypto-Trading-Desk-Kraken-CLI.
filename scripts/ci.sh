#!/usr/bin/env bash
# scripts/ci.sh
set -Eeuo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$ROOT_DIR"

for command_name in cargo rustc; do
    if ! command -v "$command_name" >/dev/null 2>&1; then
        printf 'ERROR: required command not found: %s\n' "$command_name" >&2
        exit 127
    fi
done

printf '\n== Toolchain ==\n'
rustc --version
cargo --version

printf '\n== Workspace metadata ==\n'
cargo metadata --no-deps --format-version 1 >/dev/null

printf '\n== Formatting ==\n'
cargo fmt --all -- --check

printf '\n== Clippy ==\n'
cargo clippy --workspace --all-targets -- -D warnings

printf '\n== Tests ==\n'
cargo test --workspace

printf '\n== Dashboard ==\n'
# The dashboard is a TypeScript/Vite client; build it when Node is available
# so the full local gate covers the frontend too.
if command -v npm >/dev/null 2>&1; then
    (cd apps/desk-dashboard && npm run build)
else
    printf 'npm not available; dashboard build skipped\n'
fi

printf '\nAll local CI checks passed.\n'
