//! FR-14/NFR-9 idempotency of the backfill: the same legislature run twice
//! converges — identical reports, identical counts in every table, one
//! freshness row that is updated rather than duplicated, and no re-fetch of
//! the export the raw cache already holds (NFR-9 read-through).

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use super::{harness, portal};

/// The dataset's freshness row for one legislature; the re-run evidence.
async fn freshness(pool: &PgPool, legislature: &str) -> (i32, DateTime<Utc>) {
    harness::freshness(pool, "iniciativas", legislature)
        .await
        .expect("freshness row of an ingested legislature")
}

#[tokio::test]
async fn the_same_legislature_backfills_idempotently() {
    let Some(session) = harness::open().await else { return };
    portal::seed_portal(&session.pool).await;
    portal::seed_folder(&session.pool, "II").await;
    portal::seed_export(&session.pool, "II", &portal::real_export()).await;

    let first = harness::backfill(&session.pool, &harness::options(false), 2).await.expect("first II backfill");
    assert!(first[0].rows > 0, "the fixture export publishes rows: {first:?}");
    let before = harness::counts(&session.pool).await;
    let (rows_before, first_at) = freshness(&session.pool, "II").await;

    let second = harness::backfill(&session.pool, &harness::options(false), 2).await.expect("second II backfill");
    assert_eq!(second, first, "the re-run reports the exact same replace");
    assert_eq!(
        harness::counts(&session.pool).await,
        before,
        "no row, no id and no raw-cache entry changed — the re-run did not even re-fetch"
    );
    let (rows_after, second_at) = freshness(&session.pool, "II").await;
    assert_eq!(rows_after, rows_before, "row_count converges");
    assert_eq!(rows_after, first[0].rows, "freshness counts what the report published");
    assert!(second_at >= first_at, "freshness advances, it is never duplicated");
}
