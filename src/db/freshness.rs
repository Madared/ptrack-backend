//! FR-31 freshness: `ingestion_freshness` upsert/read (tech-lead decision 4).
//! Owned by t1; t5 calls `upsert_freshness` inside the data-replace transaction.

use chrono::{DateTime, Utc};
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
/// writer clocks cannot skew freshness.
pub async fn upsert_freshness(
    pool: &PgPool,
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
    .execute(pool)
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
