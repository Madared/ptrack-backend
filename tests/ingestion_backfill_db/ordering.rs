//! AD-12/FR-31 selection: `--backfill-next` picks the oldest pending
//! legislature of the range II→current-1, in ascending order, never re-picks
//! a completed one, never leaves the range (neither `Constituinte`, `I` nor
//! the current legislature), and refuses loudly once the range is done.

use sqlx::PgPool;

use ptrack_backend::ingestion::IngestError;
use ptrack_backend::ingestion::dataset_current::Report;

use super::{harness, portal};

/// Seed one legislature's folder + export, then run the `--backfill-next`
/// pass that must pick exactly that legislature.
async fn next_backfills(pool: &PgPool, label: &str, body: &str) -> Vec<Report> {
    portal::seed_folder(pool, label).await;
    portal::seed_export(pool, label, body).await;
    harness::backfill_next(pool, &harness::options(false))
        .await
        .expect("--backfill-next run")
}

#[tokio::test]
async fn backfill_next_walks_ii_to_current_minus_one_in_order() {
    let Some(session) = harness::open().await else { return };
    portal::seed_portal(&session.pool).await;
    // Nothing ingested: the range opens at II — Constituinte and I are out.
    assert_eq!(harness::oldest_pending(&session.pool).await.unwrap(), 2);

    let second = next_backfills(&session.pool, "II", &portal::real_export()).await;
    assert!(second[0].rows > 0, "it backfilled II: {second:?}");
    assert!(harness::freshness(&session.pool, "iniciativas", "II").await.is_some());
    assert_eq!(
        harness::oldest_pending(&session.pool).await.unwrap(),
        3,
        "ascending: the completed II is never re-picked"
    );

    let third = next_backfills(&session.pool, "III", &portal::single_record_export("III")).await;
    assert!(third[0].rows > 0, "it backfilled III: {third:?}");
    assert!(harness::freshness(&session.pool, "iniciativas", "III").await.is_some());

    // Range II..current-1 (= III, current is IV) exhausted: loud refusal —
    // the current legislature is t5's job, and I/Constituinte never enter.
    let error = harness::oldest_pending(&session.pool).await.expect_err("the range is done");
    assert!(matches!(error, IngestError::Config(_)), "{error}");
    assert!(error.to_string().contains("already ingested"), "{error}");
}
