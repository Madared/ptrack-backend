//! FR-8 audit trail: every fetched payload cached raw with its source URL
//! and fetch timestamp, content-hash deduped. t1 declared the table and the
//! writers; t5 (this item) uses them and adds the read-through lookup the
//! NFR-9 cache policy needs plus the optional retention prune.

use chrono::{DateTime, Duration, Utc};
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
    pub legislature_id: Option<String>,
    /// Exact URL the payload came from, with the rotating `path=` download
    /// token faked at capture time (`redact_export_url`, FR-7/FR-8).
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

/// The URL stored as metadata instead of the live one: the portal's rotating
/// `path=<token>` download parameter of a `doc.txt`/`doc.xml` export is faked
/// as `path=FAKE` (fixture convention, t1b R10) — capture-time hygiene, FR-8:
/// a live token is non-deterministic, credential-shaped (NFR-12) and would be
/// served by `/api/v1/meta`. Pure, idempotent; other URLs pass through unchanged.
pub(crate) fn redact_export_url(url: &str) -> String {
    let Some((target, query)) = url.split_once('?') else { return url.to_string() };
    if !target.ends_with("doc.txt") && !target.ends_with("doc.xml") {
        return url.to_string();
    }
    let segments: Vec<&str> = query
        .split('&')
        .map(|segment| if segment.starts_with("path=") { "path=FAKE" } else { segment })
        .collect();
    format!("{target}?{}", segments.join("&"))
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
    // Redact before keying: the (source_url, sha256) dedupe key normalizes the
    // rotating token, so the same bytes under a new token hit the same row.
    let source_url = redact_export_url(source_url);
    let sha256 = content_sha256(payload);
    let row: Option<(i64,)> = sqlx::query_as(
        "INSERT INTO raw_fetch (dataset, legislature_id, source_url, sha256, media, payload)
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
        "SELECT id, dataset, legislature_id, source_url, fetched_at, sha256, media, payload
         FROM raw_fetch
         WHERE dataset = $1 AND ($2::text IS NULL OR legislature_id = $2)
         ORDER BY fetched_at DESC, id DESC
         LIMIT 1",
    )
    .bind(dataset)
    .bind(legislature_id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Most recently cached payload for one exact URL (a rotated token is a
/// different URL, so a hit here means the same address was already fetched).
pub async fn latest_raw_for_url(
    pool: &PgPool,
    dataset: &str,
    source_url: &str,
) -> Result<Option<RawFetch>, DbError> {
    let row = sqlx::query_as::<_, RawFetch>(
        "SELECT id, dataset, legislature_id, source_url, fetched_at, sha256, media, payload
         FROM raw_fetch
         WHERE dataset = $1 AND source_url = $2
         ORDER BY fetched_at DESC, id DESC
         LIMIT 1",
    )
    .bind(dataset)
    .bind(source_url)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Cached payload for a dataset (+legislature) no older than `max_age`, the
/// read-through reuse that keeps re-runs off the network (NFR-9).
///
/// The scope is matched EXACTLY (`IS NOT DISTINCT FROM`): a listing page and
/// that page's own folder listing share a label and differ only by scope, so
/// a loose match would hand the caller a folder listing where it asked for
/// the parent page (found by the first live run against the portal).
pub async fn fresh_raw_within(
    pool: &PgPool,
    dataset: &str,
    legislature_id: Option<&str>,
    max_age: Duration,
    now: DateTime<Utc>,
) -> Result<Option<RawFetch>, DbError> {
    let cutoff = now - max_age;
    let row = sqlx::query_as::<_, RawFetch>(
        "SELECT id, dataset, legislature_id, source_url, fetched_at, sha256, media, payload
         FROM raw_fetch
         WHERE dataset = $1 AND legislature_id IS NOT DISTINCT FROM $2 AND fetched_at >= $3
         ORDER BY fetched_at DESC, id DESC
         LIMIT 1",
    )
    .bind(dataset)
    .bind(legislature_id)
    .bind(cutoff)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

/// Apply the `PTRACK_RAW_RETENTION` policy: `None` keeps everything (the
/// default), `Some(days)` drops audit rows older than that many days.
///
/// `raw_fetch` is an internal audit table, not a served dataset, so pruning it
/// never touches the last-good snapshot (FR-14).
pub async fn prune_raw_cache(pool: &PgPool, keep_days: Option<i32>) -> Result<u64, DbError> {
    let Some(days) = keep_days else {
        return Ok(0);
    };
    let result = sqlx::query("DELETE FROM raw_fetch WHERE fetched_at < now() - make_interval(days => $1)")
        .bind(days)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stored_url_never_carries_a_live_download_token() {
        let live = "https://app.parlamento.pt/webutils/docs/doc.txt?path=ROTATING&fich=X_json.txt&Inline=true";
        let faked = "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=X_json.txt&Inline=true";
        assert_eq!(redact_export_url(live), faked, "token in, FAKE out");
        assert_eq!(redact_export_url(&faked), faked, "idempotent: a redacted row re-stores unchanged");
        let xml = "https://app.parlamento.pt/webutils/docs/doc.xml?path=ROTATING&fich=X.xml";
        assert_eq!(redact_export_url(xml), "https://app.parlamento.pt/webutils/docs/doc.xml?path=FAKE&fich=X.xml");
        let listing = "https://x.invalid/Cidadania/Paginas/DAIniciativas.aspx?t=AA&Path=BB";
        assert_eq!(redact_export_url(listing), listing, "listing tokens are out of scope");
        assert_eq!(redact_export_url("https://x.invalid/plain"), "https://x.invalid/plain");
    }
}
