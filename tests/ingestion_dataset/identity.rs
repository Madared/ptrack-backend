//! Sections 14-15: the A4.1 identity audit — the index path never inserts
//! a person, the per-legislature name rows (migration 0061, ruling A6) hold
//! only genuinely different published spellings, and `name_key`/`resolved_by`
//! state on every diverger row and in the detail object which key matched.

use super::{helpers, scratch::count};

#[tokio::test]
async fn identity_columns_hold_only_published_differing_spellings() {
    let Some(pool) = helpers::diverging_pool("ident").await else { return };
    assert_eq!(count(&pool, "deputies").await, 1, "a detalhe name never creates a deputy (A4 §3)");
    let (equal_keys, short_rows): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE n.short_name_norm = d.name_norm), count(*)
         FROM deputy_parliamentary_names n JOIN deputies d ON d.id = n.deputy_id",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(equal_keys, 0, "an equal spelling is never stored (A4.1 1b, A6 R2.4)");
    assert_eq!(short_rows, 1, "the published short name is stored for its own era");
    let (key,): (String,) = sqlx::query_as(
        "SELECT name_key FROM ballots WHERE roll_call_id = '190004' AND deputy_id = 'd-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(key, "parliamentary_name", "the row states which key matched");
}

#[tokio::test]
async fn resolved_by_splits_divergers_by_matched_key() {
    let Some(pool) = helpers::diverging_pool("resolved").await else { return };
    let detail = helpers::initiatives_detail(&pool).await;
    assert_eq!(detail["resolved_by"]["parliamentary_name"], 1, "resolved_by telemetry (A4.1 §3)");
    assert_eq!(detail["resolved_by"]["full_name"], 0, "the other ballot is a roll_call, not a name match");
    assert_eq!(detail["ballot_recorded_divergence"], 1);
}
