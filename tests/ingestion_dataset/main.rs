//! Gated live-Postgres suite for t5: the FR-14/FR-8/NFR-9/A4/A4.1 invariants
//! that no unit test can prove — one transaction per dataset through the
//! REAL write path (`dataset_current::Prepared`), all-or-nothing on an FK
//! failure, the zero-row wipe guard, idempotent re-runs, `party_block_votes`
//! capture with zero invented ballots (A3), the raw-cache audit trail, the
//! NFR-9 interval gate and `--dry-run`. Runs only with `PTRACK_DB_TESTING=1`
//! against per-test scratch databases (parallel-safe; same pattern as
//! `tests/db_live.rs`); plain `cargo test` skips them. No network: rows are
//! built in the shapes the parsers produce.
//!
//! Split per numbered invariant group into submodules (function-length gate:
//! the suite was one 180-line `#[tokio::test]`).

mod cache_guards;
mod divergence;
mod gates;
mod helpers;
mod identity;
mod names;
mod replaces;
mod rosters;
mod rows;
mod scratch;
