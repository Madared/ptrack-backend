//! AC7 and `--dry-run` (FR-14): a legislature whose export parses to zero
//! rows is refused LOUDLY even though the database holds none of it — the
//! t5 wipe guard alone would let a first backfill of an empty export pass —
//! and a dry run reports the replace while rolling every write back.

use ptrack_backend::ingestion::IngestError;

use super::{harness, portal};

#[tokio::test]
async fn a_zero_row_legislature_is_refused_loudly() {
    let Some(session) = harness::open().await else { return };
    portal::seed_portal(&session.pool).await;
    portal::seed_folder(&session.pool, "II").await;
    portal::seed_export(&session.pool, "II", &portal::empty_export()).await;
    let before = harness::counts(&session.pool).await;

    let error = harness::backfill(&session.pool, &harness::options(false), 2)
        .await
        .expect_err("an export publishing nothing must be refused");
    assert!(matches!(error, IngestError::ZeroRows(_)), "the refusal is its own failure class: {error}");
    assert!(error.to_string().contains("parsed zero rows"), "{error}");
    assert_eq!(harness::counts(&session.pool).await, before, "the refusal wrote nothing");
    assert!(
        harness::freshness(&session.pool, "iniciativas", "II").await.is_none(),
        "an empty export is never recorded as ingested (AC7)"
    );
}

#[tokio::test]
async fn a_dry_run_reports_the_replace_and_writes_nothing() {
    let Some(session) = harness::open().await else { return };
    portal::seed_portal(&session.pool).await;
    portal::seed_folder(&session.pool, "II").await;
    portal::seed_export(&session.pool, "II", &portal::real_export()).await;
    let before = harness::counts(&session.pool).await;

    let reports = harness::backfill(&session.pool, &harness::options(true), 2)
        .await
        .expect("--dry-run succeeds");
    assert!(reports[0].rows > 0, "it reports what a real run would publish: {reports:?}");
    assert_eq!(
        harness::counts(&session.pool).await,
        before,
        "--dry-run rolled every write back: rows, FK closure and freshness"
    );
    assert!(harness::freshness(&session.pool, "iniciativas", "II").await.is_none());
}
