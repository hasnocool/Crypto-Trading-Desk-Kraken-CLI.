# ADR-0008: serde and serde_json for the paper event journal

- Status: Accepted
- Date: 2026-12-04
- Milestone: 5

## Context

Milestone 5 introduces durable paper-portfolio state: an append-only event journal persisted as JSON Lines and replayed on startup. The journal needs deterministic serialization and deserialization of the domain event enum, with bounded sizes and strict schema validation on restore. AGENTS.md requires new serialization dependencies to be justified in an ADR.

Alternatives considered were hand-rolled encoding (more code, more bug surface, no ecosystem tooling), bincode (compact but opaque, painful to inspect and diff during recovery), and a database (SQLite is already planned per ADR-0005 but is not yet introduced; the journal is the first durable artifact and predates the database milestone).

## Decision

Use `serde` with `derive` and `serde_json` as workspace dependencies for the journal:

- Events serialize as one JSON object per line; whole-file replacement writes use a temp file plus atomic rename.
- Deserialization is strict: unknown or malformed records fail closed; the schema version is validated on restore.
- JSON is chosen over binary formats because operators must be able to inspect, diff, and recover journals with standard tools.
- `serde_json` keeps `arbitrary_precision` enabled, consistent with exact decimal strings for financial values.

## Consequences

Positive:
- Inspectable, diffable, recoverable journal format.
- Strict typed deserialization fails closed on malformed records.
- No database dependency before its introducing milestone.

Trade-offs:
- JSON is larger than a binary format; the 64 MiB cap bounds this.
- Serialization/deserialization is CPU work and runs inside `spawn_blocking`.
- Field renames become compatibility events; schema version bumps must be deliberate.

## Revisit when

The SQLite persistence layer (ADR-0005) replaces the journal, or journal size/performance measurements justify a binary format.