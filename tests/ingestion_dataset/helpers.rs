//! Shared fixtures for the gated suite: the base replace sequence every
//! stateful test needs, and the freshness-detail reader.

use sqlx::PgPool;

use ptrack_backend::ingestion::Dataset;

use super::{rows, scratch};

/// A scratch DB with the three base datasets replaced once each (reference,
/// deputies, group-only initiatives) - the live snapshot state sections
/// 3-15 of the original suite assumed.
pub async fn core_pool(tag: &str) -> Option<PgPool> {
    let Some(pool) = scratch::scratch_pool(tag).await else { return None };
    rows::prepared(Dataset::Legislatures, rows::reference()).replace(&pool, false).await.unwrap();
    rows::prepared(Dataset::Deputies, rows::deputies()).replace(&pool, false).await.unwrap();
    rows::prepared(Dataset::Initiatives, rows::initiatives(false)).replace(&pool, false).await.unwrap();
    Some(pool)
}

/// The same, with one stated full-nominal ballot published (section 4).
pub async fn ballots_pool(tag: &str) -> Option<PgPool> {
    let Some(pool) = core_pool(tag).await else { return None };
    rows::prepared(Dataset::Initiatives, rows::initiatives(true)).replace(&pool, false).await.unwrap();
    Some(pool)
}

/// The same, then the A4 divergence replace (roll call 190004 + one
/// recorded diverger + one skip).
pub async fn diverging_pool(tag: &str) -> Option<PgPool> {
    let Some(pool) = ballots_pool(tag).await else { return None };
    rows::prepared(Dataset::Initiatives, rows::initiatives_diverging()).replace(&pool, false).await.unwrap();
    Some(pool)
}

/// `row_count_detail` of the initiatives freshness row, as jsonb.
pub async fn iniciativas_detail(pool: &PgPool) -> serde_json::Value {
    sqlx::query_as::<_, (serde_json::Value,)>(
        "SELECT row_count_detail FROM ingestion_freshness WHERE dataset = 'iniciativas'",
    )
    .fetch_one(pool)
    .await
    .unwrap()
    .0
}
