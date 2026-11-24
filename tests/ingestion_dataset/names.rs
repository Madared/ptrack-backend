//! Sections 16-19: t6b's per-legislature parliamentary names (tech-lead
//! ruling A6) — the same person may be spelled differently in two rosters and
//! must resolve by its own era's spelling in each; a roster write for one era
//! leaves the other era's rows untouched; the A4.1 1(b) equality rule is now
//! the no-row rule; and a roster that stops publishing a name deletes it.

use ptrack_backend::db;
use ptrack_backend::ingestion::Dataset;
use ptrack_backend::ingestion::deputy_index::DeputyIndex;

use super::{rosters, scratch::{count, scratch_pool}};

const CURRENT: &str = "XVII";
const HISTORICAL: &str = "XVI";

/// Write one era's roster through the real `deputados` write path.
async fn roster(pool: &sqlx::PgPool, era: &str, entries: &[ptrack_backend::db::ingest::DeputyRow]) {
    let prepared = rosters::prepared_in(Dataset::Deputies, rosters::roster_of(era, entries), era);
    prepared.replace(pool, false).await.expect("roster replace");
}

/// The stored name rows of one era: `(deputy_id, short_name_norm)`.
async fn names_of(pool: &sqlx::PgPool, era: &str) -> Vec<(String, String)> {
    sqlx::query_as(
        "SELECT deputy_id, short_name_norm FROM deputy_parliamentary_names
         WHERE legislature_id = $1 ORDER BY deputy_id",
    )
    .bind(era)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The identity rows the ONE index query returns for one era.
async fn index_for(pool: &sqlx::PgPool, era: &str) -> DeputyIndex {
    let all = db::freshness::deputy_index_rows(pool).await.unwrap();
    DeputyIndex::build(all.into_iter().filter(|r| r.legislature_id == era).collect())
}

#[tokio::test]
async fn one_person_keeps_a_different_name_per_legislature() {
    let Some(pool) = scratch_pool("names_two_eras").await else { return };
    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha"))]).await;
    roster(&pool, HISTORICAL, &[rosters::entry("d-9", "Rui Silva", HISTORICAL, Some("Rudrigues"))]).await;

    assert_eq!(
        names_of(&pool, CURRENT).await,
        vec![("d-9".to_string(), "rui rocha".to_string())],
        "the current roster keeps its own spelling"
    );
    assert_eq!(
        names_of(&pool, HISTORICAL).await,
        vec![("d-9".to_string(), "rudrigues".to_string())],
        "the historical roster keeps its own spelling (0052 could not)"
    );
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 2, "one row per person per era");

    let current = index_for(&pool, CURRENT).await;
    assert_eq!(current.resolve("XVII", "Rui Rocha", "PS").deputy_id(), Some("d-9"));
    assert!(current.resolve("XVII", "Rudrigues", "PS").deputy_id().is_none(), "no borrowed era name");

    let historical = index_for(&pool, HISTORICAL).await;
    assert_eq!(historical.resolve("XVI", "Rudrigues", "PS").deputy_id(), Some("d-9"));
    assert!(historical.resolve("XVI", "Rui Rocha", "PS").deputy_id().is_none());
}

#[tokio::test]
async fn a_backfill_roster_write_leaves_the_current_era_untouched() {
    let Some(pool) = scratch_pool("names_isolation").await else { return };
    roster(&pool, CURRENT, &[
        rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha")),
        rosters::entry("d-8", "Ana Costa", CURRENT, Some("Ana Lima")),
    ]).await;
    let before = names_of(&pool, CURRENT).await;

    roster(&pool, HISTORICAL, &[rosters::entry("d-9", "Rui Silva", HISTORICAL, Some("Rudrigues"))]).await;
    assert_eq!(names_of(&pool, CURRENT).await, before, "the old overwrite bug is structurally gone");

    // and the reverse: a current write never touches the historical rows
    let historical_before = names_of(&pool, HISTORICAL).await;
    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha Updated"))]).await;
    assert_eq!(names_of(&pool, HISTORICAL).await, historical_before);
    assert_eq!(names_of(&pool, CURRENT).await, vec![("d-9".to_string(), "rui rocha updated".to_string())]);
}

#[tokio::test]
async fn an_equal_spelling_stores_no_name_row_and_a_dropped_name_is_deleted() {
    let Some(pool) = scratch_pool("names_no_row").await else { return };
    // The parser never states a short name equal to the official one; the
    // writer's no-row rule (A6 R2.4) keeps that invariant regardless.
    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, Some("rui  silva"))]).await;
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 0, "equality means no row");

    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha"))]).await;
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 1);

    // the same roster republished without a second spelling
    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, None)]).await;
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 0, "a dropped name is deleted, not left stale");
}

#[tokio::test]
async fn a_person_absent_from_the_new_roster_loses_its_name_row() {
    let Some(pool) = scratch_pool("names_replace").await else { return };
    roster(&pool, CURRENT, &[
        rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha")),
        rosters::entry("d-7", "Joao Neves", CURRENT, Some("J. Neves")),
    ]).await;
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 2);

    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha"))]).await;
    assert_eq!(
        names_of(&pool, CURRENT).await,
        vec![("d-9".to_string(), "rui rocha".to_string())],
        "the table mirrors the roster for that era (A6 R2.5)"
    );
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 1);

    roster(&pool, CURRENT, &[rosters::entry("d-9", "Rui Silva", CURRENT, Some("Rui Rocha"))]).await;
    assert_eq!(count(&pool, "deputy_parliamentary_names").await, 1, "an identical re-run changes nothing (FR-14)");
}
