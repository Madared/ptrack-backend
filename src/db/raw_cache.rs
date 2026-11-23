//! FR-8 audit trail: every fetched payload cached raw with its source URL
//! and fetch timestamp, content-hash deduped. Owned by t1; consumed by t5.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::db::DbError;

/// One `raw_fetch` row (backend-internal, FR-10).
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct RawFetch {
    /// Surrogate row id (the only non-opaque id: this table is internal audit).
    pub id: i64,
    /// Dataset name the payload belongs to (e.g. `"iniciativas"`).
    pub dataset: String,
    /// Legislature id when the payload is legislature-scoped.
    pub legislatura_id: Option<String>,
    /// Exact URL the payload came from (FR-7/FR-8).
    pub source_url: String,
    /// DB-generated fetch time (FR-8).
    pub fetched_at: DateTime<Utc>,
    /// Lowercase hex sha256 of `payload`.
    pub sha256: String,
    /// Content type as served by the portal.
    pub media: String,
    /// Raw body, stored verbatim.
    pub payload: String,
}

/// Lowercase hex sha256 of a payload — the content identity used for dedupe
/// and, with a delimited key, for deterministic child-row ids in `db::write`.
pub fn content_sha256(payload: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(payload.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Store a fetched payload; returns the new row id, or `None` when the same
/// content for the same URL is already cached (content-hash dedupe).
pub async fn store_raw_fetch(
    pool: &PgPool,
    dataset: &str,
    legislature_id: Option<&str>,
    source_url: &str,
    media: &str,
    payload: &str,
) -> Result<Option<i64>, DbError> {
    let sha256 = content_sha256(payload);
    let row: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO raw_fetch (dataset, legislatura_id, source_url, sha256, media, payload)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (source_url, sha256) DO NOTHING
         RETURNING id",
    )
    .bind(dataset)
    .bind(legislature_id)
    .bind(source_url)
    .bind(&sha256)
    .bind(media)
    .bind(payload)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.0))
}

/// Most recently cached payload for a dataset (+legislature when scoped).
pub async fn latest_raw_for(
    pool: &PgPool,
    dataset: &str,
    legislature_id: Option<&str>,
) -> Result<Option<RawFetch>, DbError> {
    let row = sqlx::query_as::<_, RawFetch>(
        "SELECT id, dataset, legislatura_id, source_url, fetched_at, sha256, media, payload
         FROM raw_fetch
         WHERE dataset = $1 AND ($2::text IS NULL OR legislatura_id = $2)
         ORDER BY fetched_at DESC, id DESC
         LIMIT 1",
    )
    .bind(dataset)
    .bind(legislature_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}
