//! FR-31 freshness: `ingestion_freshness` upsert/read (tech-lead decision 4).
//! t1 declared the table and the pool-based readers; t5 finishes the writer so
//! it runs inside the dataset transaction (FR-14: data and freshness commit
//! together) and adds the NFR-9 run-interval read.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgPool;

use crate::db::DbError;

/// Per-dataset freshness for `meta.datasets[]` (contract §5.9).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct DatasetFreshness {
    /// Dataset name, e.g. `"iniciativas"` (Portuguese value, AD-8).
    pub dataset: String,
    /// `MAX(last_success_at)` across legislatures for this dataset.
    pub last_updated: DateTime<Utc>,
    /// Source URL of the most recent successful fetch for the dataset.
    pub source_url: String,
}

/// Record one successful dataset replace for `(dataset, legislature_id)`.
///
/// `row_count` is informational; the timestamp is DB-generated (`now()`) so
/// writer clocks cannot skew freshness. Takes any executor: pass the open
/// transaction so freshness commits with the data (FR-14).
pub async fn upsert_freshness<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    dataset: &str,
    legislature_id: &str,
    source_url: &str,
    row_count: i32,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO ingestion_freshness (dataset, legislature_id, last_success_at, source_url, row_count)
         VALUES ($1, $2, now(), $3, $4)
         ON CONFLICT (dataset, legislature_id)
         DO UPDATE SET last_success_at = now(), source_url = $3, row_count = $4",
    )
    .bind(dataset)
    .bind(legislature_id)
    .bind(source_url)
    .bind(row_count)
    .execute(tx)
    .await?;
    Ok(())
}

/// `meta.attribution.data_as_of`: the most recent successful ingestion of
/// any dataset, or `None` on an empty database (t2 renders the fallback).
pub async fn data_as_of(pool: &PgPool) -> Result<Option<DateTime<Utc>>, DbError> {
    let row: (Option<DateTime<Utc>>,) =
        sqlx::query_as("SELECT MAX(last_success_at) FROM ingestion_freshness")
            .fetch_one(pool)
            .await?;
    Ok(row.0)
}

/// Per-dataset freshness rows feeding `meta.datasets[]` (contract §5.9).
pub async fn dataset_freshness(pool: &PgPool) -> Result<Vec<DatasetFreshness>, DbError> {
    let rows = sqlx::query_as::<_, DatasetFreshness>(
        "SELECT dataset,
                MAX(last_success_at) AS last_updated,
                (ARRAY_AGG(source_url ORDER BY last_success_at DESC))[1] AS source_url
         FROM ingestion_freshness
         GROUP BY dataset",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

/// NFR-9 run gate: the most recent success of one dataset, if any.
///
/// `Ok(None)` means the dataset has never been ingested, so a run is always
/// allowed; the caller compares the rest against
/// `PTRACK_INGEST_MIN_INTERVAL_HOURS`.
pub async fn last_success_at(
    pool: &PgPool,
    dataset: &str,
) -> Result<Option<DateTime<Utc>>, DbError> {
    let row: (Option<DateTime<Utc>>,) = sqlx::query_as(
        "SELECT MAX(last_success_at) FROM ingestion_freshness WHERE dataset = $1",
    )
    .bind(dataset)
    .fetch_one(pool)
    .await?;
    Ok(row.0)
}

/// True when the dataset succeeded less than `min_interval` ago (NFR-9):
/// refuse the run and perform no HTTP fetch at all. Pure, unit-tested.
pub fn interval_blocks(last: Option<DateTime<Utc>>, now: DateTime<Utc>, min: Duration) -> bool {
    match last {
        Some(at) => now - at < min,
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(secs: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(secs, 0).expect("valid ts")
    }

    #[test]
    fn never_ingested_dataset_is_never_blocked() {
        assert!(!interval_blocks(None, at(1_000_000), Duration::hours(24)));
    }

    #[test]
    fn success_inside_the_interval_blocks_a_rerun() {
        let now = at(1_000_000);
        assert!(interval_blocks(Some(now - Duration::hours(2)), now, Duration::hours(24)));
    }

    #[test]
    fn success_outside_the_interval_allows_the_rerun() {
        let now = at(1_000_000);
        assert!(!interval_blocks(Some(now - Duration::hours(25)), now, Duration::hours(24)));
    }
}
