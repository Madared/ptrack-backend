//! The `data_quality_check` audit log (FR-28): the one append every verdict
//! gets, and the 24 h reuse read (NFR-9) that keeps a re-run from dialing the
//! third party again.

use chrono::{DateTime, Utc};
use sqlx::PgPool;

use crate::db::DbError;

/// One row of `data_quality_check` as the tool hands it to the writer.
#[derive(Debug, Clone)]
pub struct CheckLog<'a> {
    /// Legislature this check covered.
    pub legislature_id: &'a str,
    /// Roll call the two sides were compared on.
    pub roll_call_id: &'a str,
    /// Our side of the verdict: counts + spot-checked ballots (A4 §8).
    pub our_summary: &'a serde_json::Value,
    /// Independent source that was consulted.
    pub source_name: &'a str,
    /// The auditable URL the verdict was measured against.
    pub source_url: &'a str,
    /// Verdict status (the migration's CHECK vocabulary).
    pub status: &'a str,
    /// Discrepancy lines or failure reason; `None` on a clean pass.
    pub detail: Option<&'a str>,
}

/// Append one audit row. Never called from a request handler (AD-4, NFR-8).
pub async fn log_check(pool: &PgPool, log: &CheckLog<'_>) -> Result<(), DbError> {
    const INSERT_SQL: &str = "INSERT INTO data_quality_check (legislature_id, roll_call_id,
                our_summary, source_name, source_url, status, detail)
         VALUES ($1, $2, $3, $4, $5, $6, $7)";
    sqlx::query(INSERT_SQL)
        .bind(log.legislature_id)
        .bind(log.roll_call_id)
        .bind(log.our_summary)
        .bind(log.source_name)
        .bind(log.source_url)
        .bind(log.status)
        .bind(log.detail)
        .execute(pool)
        .await?;
    Ok(())
}

/// A previously logged verdict, read back for the NFR-9 reuse rule.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LoggedCheck {
    /// Roll call the cached verdict was taken on.
    pub roll_call_id: String,
    /// Cached `our_summary` exactly as recorded.
    pub our_summary: serde_json::Value,
    /// Independent source the cached verdict came from.
    pub source_name: String,
    /// Auditable URL recorded with the verdict.
    pub source_url: String,
    /// Cached status (migration CHECK vocabulary).
    pub status: String,
    /// Cached discrepancy / failure detail.
    pub detail: Option<String>,
    /// When the cached verdict was measured.
    pub checked_at: DateTime<Utc>,
}

/// Newest verdict for one legislature logged within the reuse window.
///
/// The window is a bind (explicitly cast: named-argument calls cannot infer
/// sqlx's untyped parameter), never a built string; a re-run inside it reuses
/// the recorded result instead of dialing the third party again (NFR-9).
///
/// Failure statuses replay too: a `source_unavailable` or `parse_error`
/// verdict is cached like a pass (the third party was already asked), and
/// `--force` — skipping this read — is the escape hatch to re-measure now.
pub async fn recent_check(
    pool: &PgPool,
    legislature_id: &str,
    within_hours: i64,
) -> Result<Option<LoggedCheck>, DbError> {
    const CACHE_SQL: &str = "SELECT roll_call_id, our_summary, source_name, source_url,
        status, detail, checked_at
 FROM data_quality_check
 WHERE legislature_id = $1 AND checked_at > now() - make_interval(hours => $2::int)
 ORDER BY checked_at DESC, id DESC LIMIT 1";
    let row = sqlx::query_as::<_, LoggedCheck>(CACHE_SQL)
        .bind(legislature_id)
        .bind(within_hours)
        .fetch_optional(pool)
        .await?;
    Ok(row)
}
