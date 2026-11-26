//! The `data_quality_check` log lifecycle (FR-28 + NFR-9): append, newest-row
//! replay inside the window, expiry outside it, and re-append idempotency of
//! the replay read (a second logged verdict does not corrupt the cache hit).

use sqlx::PgPool;

use ptrack_backend::db::quality;

/// The summary document one check would store (shape of `outcome::summary`).
fn summary(roll_call: &str) -> serde_json::Value {
    serde_json::json!({
        "initiative_id": "i-9",
        "ar_source_url": format!("https://ar/{roll_call}"),
    })
}

pub async fn log_write_then_replay(pool: &PgPool) {
    let summary = summary("r-rich");
    quality::log_check(pool, &quality::CheckLog {
        legislature_id: "l-9", roll_call_id: "r-rich", our_summary: &summary,
        source_name: "openar.pt",
        source_url: "https://api.openar.pt/v1/votacoes/r-rich?iniciativa_id=i-9",
        status: "pass", detail: None,
    }).await.unwrap();
    assert_eq!(count_log(pool).await, 1, "one row per check");
    let hit = quality::recent_check(pool, "l-9", 24).await.unwrap().expect("cached verdict");
    assert_eq!(hit.status, "pass");
    assert_eq!(hit.roll_call_id, "r-rich");
    assert!(hit.detail.is_none());
    assert!(hit.source_url.starts_with("https://api.openar.pt/"), "auditable URL stored");
}

pub async fn reuse_window_and_force(pool: &PgPool) {
    // A second logged verdict (the force path appends, never updates): the
    // replay read still returns exactly one newest row, not a mixture.
    let summary = summary("r-plain");
    quality::log_check(pool, &quality::CheckLog {
        legislature_id: "l-9", roll_call_id: "r-plain", our_summary: &summary,
        source_name: "openar.pt", source_url: "https://api.openar.pt/v1/votacoes/r-plain",
        status: "mismatch", detail: Some("group PS: ours=favorable source=contra"),
    }).await.unwrap();
    assert_eq!(count_log(pool).await, 2, "the log is an append-only audit trail");
    let hit = quality::recent_check(pool, "l-9", 24).await.unwrap().expect("newest");
    assert_eq!(hit.status, "mismatch");
    assert_eq!(hit.roll_call_id, "r-plain");
    assert_eq!(hit.detail.as_deref().unwrap(), "group PS: ours=favorable source=contra");
    assert!(quality::recent_check(pool, "no-such-legislature", 24).await.unwrap().is_none());
    // Outside the window (0 hours) nothing replays; the caller re-checks.
    assert!(quality::recent_check(pool, "l-9", 0).await.unwrap().is_none(), "expired cache re-checks");
}

async fn count_log(pool: &PgPool) -> i64 {
    super::harness::count(pool, "data_quality_check").await
}
