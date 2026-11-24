//! FR-14/AC7 atomicity of the backfill: whatever fails — the parse of a
//! broken export or a constraint inside the dataset transaction — the served
//! data before the run is byte-for-byte the served data after it, and no
//! partial legislature is visible in any table.

use ptrack_backend::db::ingest::{DatasetRows, InitiativeRows};
use ptrack_backend::domain::{Initiative, Legislature};
use ptrack_backend::ingestion::Dataset;
use ptrack_backend::ingestion::IngestError;
use ptrack_backend::ingestion::dataset_current::Prepared;
use ptrack_backend::ingestion::parse::Target;

use super::{harness, portal};

/// Seed the portal, then backfill II through the real pipeline.
async fn completed_second_legislature(pool: &sqlx::PgPool) {
    portal::seed_portal(pool).await;
    portal::seed_folder(pool, "II").await;
    portal::seed_export(pool, "II", &portal::real_export()).await;
    harness::backfill(pool, &harness::options(false), 2)
        .await
        .expect("the II backfill of the fixture export");
}

/// A failing export (AC7/FR-14): a legislature whose carrier is truncated
/// after a completed one leaves every count — including the completed
/// legislature's rows — untouched, publishes no row of its own and records
/// no freshness for a run that never landed.
#[tokio::test]
async fn a_failing_legislature_leaves_the_served_data_unchanged() {
    let Some(session) = harness::open().await else { return };
    completed_second_legislature(&session.pool).await;
    portal::seed_folder(&session.pool, "III").await;
    portal::seed_export(&session.pool, "III", &portal::truncated_export()).await;
    let before = harness::counts(&session.pool).await;

    let error = harness::backfill(&session.pool, &harness::options(false), 3)
        .await
        .expect_err("a truncated export must fail the run");
    assert!(matches!(error, IngestError::Parse(_)), "a loud parse failure: {error}");
    assert_eq!(
        harness::counts(&session.pool).await,
        before,
        "a failing legislature changes no served row and shows no partial state"
    );
    assert!(
        harness::freshness(&session.pool, "iniciativas", "III").await.is_none(),
        "an export that never parsed is never marked ingested"
    );
}

/// A failure INSIDE the dataset transaction (FR-14): the FK closure inserts
/// its legislature first, then the initiative row points at a legislature
/// neither the closure nor the table holds. The foreign-key error proves
/// the statement ran mid-transaction; the equal counts — the invented
/// legislature included — prove everything was rolled back.
#[tokio::test]
async fn a_mid_write_failure_rolls_back_the_whole_transaction() {
    let Some(session) = harness::open().await else { return };
    completed_second_legislature(&session.pool).await;
    let before = harness::counts(&session.pool).await;

    let prepared = dangling_prepared();
    let error = prepared
        .replace(&session.pool, false)
        .await
        .expect_err("the dangling initiative row must fail the write");
    assert!(matches!(error, IngestError::Db(_)), "a database failure: {error}");
    assert!(
        error.to_string().contains("foreign key"),
        "the failure is the mid-transaction constraint, not an earlier stage: {error}"
    );
    assert_eq!(
        harness::counts(&session.pool).await,
        before,
        "every partial row — the closure's invented legislature included — is gone"
    );
    assert!(harness::freshness(&session.pool, "iniciativas", "VII").await.is_none());
}

/// The failing replace: a fresh closure legislature is written first, then
/// an initiative row keyed to a legislature no write ever created.
fn dangling_prepared() -> Prepared {
    Prepared {
        dataset: Dataset::Initiatives,
        rows: DatasetRows::Initiatives(dangling_rows()),
        target: Target { legislature_id: "VII".into(), page_url: portal::INDEX_URL.into() },
        warnings: vec![],
        export_url: portal::export_url("VII"),
        files: 1,
    }
}

/// One invented legislature in the closure and one initiative row whose
/// `legislature_id` matches nothing the transaction (or the table) holds.
fn dangling_rows() -> InitiativeRows {
    InitiativeRows {
        closure: vec![Legislature {
            id: "VII".into(),
            number: 7,
            start_date: "1995-10-27".parse().unwrap(),
            end_date: None,
        }],
        initiatives: vec![Initiative {
            id: "dangling-900001".into(),
            legislature_id: "NOT-A-LEGISLATURE".into(),
            title: "A row pointing at no legislature".into(),
            number: None,
            tipo: "Projeto de Lei".into(),
            estado: None,
            last_event_date: None,
            source_url: None,
            authors: vec![],
            events: vec![],
        }],
        ..InitiativeRows::default()
    }
}
