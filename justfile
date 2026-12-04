set shell := ["bash", "-euo", "pipefail", "-c"]

default:
    @just --list

doctor:
    @rustc --version
    @cargo --version
    @cargo metadata --no-deps --format-version 1 > /dev/null
    @printf 'Workspace metadata: OK\n'

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

lint:
    cargo clippy --workspace --all-targets -- -D warnings

test:
    cargo test --workspace

check: fmt-check lint test

ci:
    scripts/ci.sh

run *args:
    cargo run -p desk-cli -- {{args}}

clean:
    cargo clean
