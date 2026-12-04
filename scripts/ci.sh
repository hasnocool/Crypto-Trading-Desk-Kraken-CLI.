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

printf '\nAll local CI checks passed.\n'
