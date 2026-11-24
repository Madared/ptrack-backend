//! Sections 8-10: the NFR-9 run-interval gate, `--dry-run` writing
//! nothing, and the keep-all raw-cache retention default.

use ptrack_backend::db;
use ptrack_backend::ingestion::Dataset;

use super::{helpers, rows, scratch::count};

#[tokio::test]
async fn interval_gate_refuses_an_immediate_second_run() {
    let Some(pool) = helpers::core_pool("gate").await else { return };
    let last = db::freshness::last_success_at(&pool, "iniciativas").await.unwrap();
    assert!(db::freshness::interval_blocks(last, chrono::Utc::now(), chrono::Duration::hours(24)));
    assert!(!db::freshness::interval_blocks(last, chrono::Utc::now(), chrono::Duration::zero()));
}

#[tokio::test]
async fn dry_run_reports_without_writing() {
    let Some(pool) = helpers::core_pool("dry").await else { return };
    let before = count(&pool, "initiatives").await;
    let report = rows::prepared(Dataset::Initiatives, rows::initiatives(true)).replace(&pool, true).await.unwrap();
    assert_eq!(report.rows, 1, "the dry run reports what it would have written");
    assert_eq!(count(&pool, "initiatives").await, before, "--dry-run writes nothing");
}

#[tokio::test]
async fn keep_all_retention_deletes_no_audit_row() {
    let Some(pool) = helpers::core_pool("keep").await else { return };
    let body = "[{\"IniId\":\"900001\"}]";
    db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), super::scratch::EXPORT, "text/plain", body)
        .await
        .unwrap();
    assert_eq!(db::raw_cache::prune_raw_cache(&pool, None).await.unwrap(), 0, "keep-all deletes nothing");
    assert_eq!(count(&pool, "raw_fetch").await, 1);
}
