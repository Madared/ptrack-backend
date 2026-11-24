//! FR-31 freshness: `ingestion_freshness` upsert/read (tech-lead decision 4).
//! t1 declared the table and the pool-based readers; t5 finishes the writer so
//! it runs inside the dataset transaction (FR-14: data and freshness commit
//! together) and adds the NFR-9 run-interval read.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgPool;

use crate::db::DbError;
use crate::db::raw_cache::redact_export_url;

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
/// `row_count` is the PRIMARY-entity count (A4 §5, unchanged meaning); the
/// timestamp is DB-generated (`now()`) so writer clocks cannot skew
/// freshness. `row_count_detail` is the A4 granularity object (jsonb),
/// written in the SAME statement, hence the same transaction (FR-14). Takes
/// any executor: pass the open transaction so freshness commits with the
/// data.
pub async fn upsert_freshness<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    dataset: &str,
    legislature_id: &str,
    source_url: &str,
    row_count: i32,
    row_count_detail: &serde_json::Value,
) -> Result<(), DbError> {
    // Capture-time redaction (FR-8 hygiene): `/api/v1/meta` serves this
    // column, so a live `path=` token must never be stored here.
    let source_url = redact_export_url(source_url);
    sqlx::query(
        "INSERT INTO ingestion_freshness (dataset, legislature_id, last_success_at, source_url,
                                         row_count, row_count_detail)
         VALUES ($1, $2, now(), $3, $4, $5)
         ON CONFLICT (dataset, legislature_id)
         DO UPDATE SET last_success_at = now(), source_url = $3, row_count = $4,
                       row_count_detail = $5",
    )
    .bind(dataset)
    .bind(legislature_id)
    .bind(source_url)
    .bind(row_count)
    .bind(row_count_detail)
    .execute(tx)
    .await?;
    Ok(())
}

/// The A4/A4.1 identity source: both published spellings of every name of
/// one mandate-bearing deputy with its group acronym, from ONE query
/// (NFR-8: the divergence parser never hits the database per name).
/// `deputies ⋈ mandates ⋈ parties` plus the A6 per-legislature name row
/// (migration 0061), joined on the SAME mandate legislature the row is keyed
/// to — so each era's index carries its own spelling and a backfill can
/// never lend (or take) one. Still exactly one query, still no `api/` use
/// (FR-10, AD-3).
pub async fn deputy_index_rows(pool: &PgPool) -> Result<Vec<crate::db::ingest::DeputyIndexRow>, DbError> {
    let rows = sqlx::query_as::<_, crate::db::ingest::DeputyIndexRow>(
        "SELECT m.legislature_id AS legislature_id, d.name_norm, n.short_name_norm, p.acronym,
                d.id AS deputy_id
         FROM deputies d
         JOIN mandates m ON m.deputy_id = d.id
         LEFT JOIN deputy_parliamentary_names n
                ON n.deputy_id = d.id AND n.legislature_id = m.legislature_id
         LEFT JOIN parties p ON p.id = m.party_id
         ORDER BY d.id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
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
