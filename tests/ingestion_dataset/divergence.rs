//! Sections 11-13: the A4 carrier shape — a stated `roll_call` ballot and
//! a printed diverger coexist on one deputy across two roll calls, each
//! with the right `vote_source`/`provenance` pair — and the
//! `row_count_detail` object is written and byte-identical on a re-run.

use ptrack_backend::ingestion::Dataset;

use super::{helpers, rows, scratch::count};

/// (vote_source, provenance) of one ballot row, keyed by roll call.
async fn carrier_of(pool: &sqlx::PgPool, roll_call: &str) -> (String, Option<String>) {
    sqlx::query_as(
        "SELECT vote_source, provenance FROM ballots WHERE deputy_id = 'd-1' AND roll_call_id = $1",
    )
    .bind(roll_call)
    .fetch_one(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn divergence_and_roll_call_rows_keep_their_carrier_shape() {
    let Some(pool) = helpers::diverging_pool("carrier").await else { return };
    let (source, prov) = carrier_of(&pool, "190001").await;
    assert_eq!(source, "roll_call", "the stated ballot keeps its carrier");
    assert_eq!(prov, None, "roll_call rows carry no provenance (AC5)");
    let (source, prov) = carrier_of(&pool, "190004").await;
    assert_eq!(source, "recorded_divergence");
    assert!(prov.is_some_and(|p| p.contains("under")), "provenance is mandatory (A4 §4)");
    // A4 §1 zero tolerance: party blocks never became ballots.
    assert_eq!(count(&pool, "party_block_votes").await, 2);
}

#[tokio::test]
async fn row_count_detail_is_written_and_identical_on_rerun() {
    let Some(pool) = helpers::diverging_pool("detail").await else { return };
    let detail = helpers::initiatives_detail(&pool).await;
    assert_eq!(detail["ballot_roll_call"], 1, "one stated full-nominal ballot");
    assert_eq!(detail["ballot_recorded_divergence"], 1, "one named diverger");
    assert!(detail["skip_reasons"].is_object());
    rows::prepared(Dataset::Initiatives, rows::initiatives_diverging()).replace(&pool, false).await.unwrap();
    assert_eq!(detail, helpers::initiatives_detail(&pool).await, "identical re-run, identical detail (AC6)");
    assert_eq!(count(&pool, "ballots").await, 2, "and no ballot row was duplicated (A4 §1)");
}
