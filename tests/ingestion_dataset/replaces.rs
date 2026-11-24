//! Sections 1-4: every dataset replace through the real write path is
//! idempotent (identical re-runs change zero rows and zero ids, FR-14/AD-6),
//! writes FK-order rows and the A3 outcome columns, and an explicitly
//! stated ballot is published exactly once.

use ptrack_backend::db;
use ptrack_backend::ingestion::Dataset;

use super::{helpers, rows, scratch::count, scratch::scratch_pool};

#[tokio::test]
async fn reference_replace_is_idempotent_and_records_freshness() {
    let Some(pool) = scratch_pool("ref").await else { return };
    let reference = rows::prepared(Dataset::Legislatures, rows::reference());
    reference.guard_wipe(&pool).await.unwrap();
    assert_eq!(reference.replace(&pool, false).await.unwrap().rows, 2);
    reference.replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "legislatures").await, 1, "a re-run changes no rows");
    assert_eq!(count(&pool, "parties").await, 1);
    assert_eq!(count(&pool, "ingestion_freshness").await, 1, "one row per dataset+legislature");
    assert!(db::data_as_of(&pool).await.unwrap().is_some(), "/meta data_as_of advances");
}

#[tokio::test]
async fn deputies_replace_writes_persons_mandates_and_closure() {
    let Some(pool) = scratch_pool("dep").await else { return };
    let deputies = rows::prepared(Dataset::Deputies, rows::deputies());
    deputies.replace(&pool, false).await.unwrap();
    deputies.replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "deputies").await, 1);
    assert_eq!(count(&pool, "mandates").await, 1);
    assert_eq!(count(&pool, "parties").await, 1, "the closure adds only what is absent");
}

#[tokio::test]
async fn group_only_replace_publishes_no_ballots_and_keeps_outcome_columns() {
    let Some(pool) = scratch_pool("noba").await else { return };
    let no_ballots = rows::prepared(Dataset::Initiatives, rows::initiatives(false));
    no_ballots.replace(&pool, false).await.unwrap();
    no_ballots.replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "initiatives").await, 1);
    assert_eq!(count(&pool, "initiative_events").await, 1, "deterministic event id");
    assert_eq!(count(&pool, "roll_calls").await, 1, "AC-4: every stated roll call is published");
    assert_eq!(count(&pool, "party_block_votes").await, 2, "party blocks as published");
    assert_eq!(count(&pool, "ballots").await, 0, "nothing was invented (A3)");
    let (unanimous, publication): (Option<bool>, Option<String>) = sqlx::query_as(
        "SELECT unanimous, publication FROM roll_calls WHERE id = '190001'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unanimous, Some(true), "A3 outcome columns are populated");
    assert_eq!(publication.as_deref(), Some("DAR I série n.º 48 de 2026-03-10"));
}

#[tokio::test]
async fn stated_ballot_is_published_exactly_once() {
    let Some(pool) = helpers::ballots_pool("ball").await else { return };
    assert_eq!(count(&pool, "ballots").await, 1);
    assert_eq!(count(&pool, "party_block_votes").await, 2, "no duplicate block rows");
    let mapped: (Option<String>,) =
        sqlx::query_as("SELECT raw_vote FROM ballots WHERE deputy_id = 'd-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(mapped.0, None, "raw_vote stays NULL for a mapped vote (FR-6)");
}
