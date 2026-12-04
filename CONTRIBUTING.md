# Contributing

## Before making changes

- Read AGENTS.md, PROJECT_PLAN.md, TODO.md, and applicable documents under docs/DECISIONS.
- Confirm the task belongs to the active milestone.
- Do not introduce features from later milestones without updating the plan and recording dependencies.

## Change requirements

- Keep pull requests focused and update documentation/contracts with code.
- Include unit, integration, contract, or property tests appropriate to the change.
- Use fixed-point/decimal types for all financial values.
- Avoid blocking operations in asynchronous runtime paths.
- Treat AI output as untrusted input and validate every boundary.
- Do not add live exchange execution or secret access.
- Record newly introduced dependencies and architectural changes in an ADR.

## Local verification

Run cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace, and scripts/ci.sh.

If a required tool is unavailable, report the exact missing tool and do not claim the check passed.

## Commit messages

Use a concise conventional format, for example:

- feat(domain): add typed market snapshot contract
- test(risk): cover concentration limit boundary
- docs(security): document agent capability restrictions
- chore(workspace): add local verification workflow
