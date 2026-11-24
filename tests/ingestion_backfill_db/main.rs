//! Gated live-Postgres suite for t6's historical backfill
//! (`dataset_backfill`, FR-31 phase 2 / FR-14 / AD-12 / AC7): the invariants
//! only a real database can prove — a failing legislature leaves the served
//! data untouched and shows no partial state, a re-run converges without
//! duplicating rows or freshness, `--backfill-next` walks II→current-1
//! ascending and never re-picks a completed legislature, a zero-row export
//! is refused loudly, and `--dry-run` rolls every write back.
//!
//! Gated exactly like the other live suites: every test skips unless
//! `PTRACK_DB_TESTING=1` with `DATABASE_URL` pointing at a scratch database
//! (never the live `ptrack`). No network: the pages discovery scrapes are
//! seeded into `raw_fetch`, which is the read-through `Cache` prefers anyway
//! (NFR-9), so the REAL discover → parse-XML → per-dataset-transaction path
//! runs unmodified. Owned by t6-ingestion-backfill.

mod atomicity;
mod harness;
mod idempotency;
mod ordering;
mod portal;
mod refusals;
