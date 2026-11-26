//! Gated live-Postgres suite for t8 (`db::quality` + `crosscheck`, FR-28):
//! the invariants only a real database can prove — the 0001..0100 chain
//! applies to a fresh scratch DB, the audit log writes and replays inside the
//! 24 h window (NFR-9), the candidate reads are deterministic and A4/A6-shaped
//! (checked-era parliamentary names), and a seeded flipped ballot is detected
//! end-to-end (AC4). Every served legislature yielding a candidate (AC3's
//! precondition) is proven read-only against the live database.
//!
//! Gated like the other live suites: skips unless `PTRACK_DB_TESTING=1`;
//! scratch databases are created and dropped here — live `ptrack` is only
//! ever connected to read-only, never written. Each session's whole script is
//! ONE `#[tokio::test]`, serialized by construction (sprint rule: gated
//! suites run serially), no network. Owned by t8-quality-check.

mod cache;
mod candidates;
mod harness;
mod seeded;

use harness::Session;

#[tokio::test]
async fn t8_quality_db_suite() {
    let Some(session) = Session::open_fresh().await else { return };
    harness::seed(&session.pool).await;
    cache::log_write_then_replay(&session.pool).await;
    cache::reuse_window_and_force(&session.pool).await;
    candidates::only_comparable_roll_calls(&session.pool).await;
    candidates::order_is_deterministic_across_reruns(&session.pool).await;
    candidates::ballots_carry_the_checked_era_names_a6(&session.pool).await;
    seeded::flipped_ballot_surfaces_as_mismatch(&session.pool).await;
    session.drop_scratch().await;
}

#[tokio::test]
async fn t8_quality_live_coverage_suite() {
    // Read-only against the live `ptrack`: proves AC3's precondition (every
    // served legislature yields a candidate). No write touches live data.
    let Some(session) = Session::open_live_readonly().await else { return };
    candidates::template_covers_every_served_legislature(&session.pool).await;
    session.drop_scratch().await;
}
