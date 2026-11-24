//! Sections 5-7: the raw-cache audit trail (FR-8) with content dedupe and
//! the fresh-within read-through, the zero-row wipe guard and the
//! all-or-nothing transaction on an FK failure (FR-14) — plus the
//! capture-time `path=FAKE` redaction at both URL-metadata writers.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ptrack_backend::db;
use ptrack_backend::ingestion::{Dataset, IngestError};
use ptrack_backend::state::{AppState, SchemaState};
use tower::ServiceExt;

use super::{helpers, rows, scratch::EXPORT, scratch::count, scratch::scratch_pool};

#[tokio::test]
async fn raw_cache_audits_dedupes_and_reuses_fresh_payloads() {
    let Some(pool) = scratch_pool("cache").await else { return };
    let body = "[{\"IniId\":\"900001\"}]";
    assert!(db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), EXPORT, "text/plain", body).await.unwrap().is_some());
    assert!(db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), EXPORT, "text/plain", body).await.unwrap().is_none());
    assert_eq!(count(&pool, "raw_fetch").await, 1, "dedupe on (source_url, sha256)");
    let cached = db::raw_cache::latest_raw_for_url(&pool, "iniciativas", EXPORT).await.unwrap().expect("row");
    assert_eq!(cached.source_url, EXPORT, "source_url is auditable by hand (FR-8)");
    let now = chrono::Utc::now();
    let fresh = db::raw_cache::fresh_raw_within(&pool, "iniciativas", Some("XVII"), chrono::Duration::hours(24), now).await.unwrap();
    assert!(fresh.is_some(), "a payload fetched now is reusable (NFR-9)");
    let aged = db::raw_cache::fresh_raw_within(&pool, "iniciativas", Some("XVII"), chrono::Duration::milliseconds(-1), now).await.unwrap();
    assert!(aged.is_none(), "an expired window never reuses");
}

/// The dedupe key is the REDACTED url plus the content hash: a rotated
/// `path=` token on the same bytes must reuse the existing row (deterministic
/// reuse across fetches), while new bytes under the same faked url must
/// insert a second row (the content-hash leg of the key).
#[tokio::test]
async fn reuse_key_survives_a_rotated_token_but_not_new_content() {
    let Some(pool) = scratch_pool("redact_reuse").await else { return };
    let token_a = "https://app.parlamento.pt/webutils/docs/doc.txt?path=TOKEN_A&fich=IniciativasXVII_json.txt";
    let token_b = "https://app.parlamento.pt/webutils/docs/doc.txt?path=TOKEN_B&fich=IniciativasXVII_json.txt";
    let faked = "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=IniciativasXVII_json.txt";
    let payload = "[{\"IniId\":\"900002\"}]";
    let id_a = db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), token_a, "text/plain", payload)
        .await.unwrap().expect("the first store inserts a row");
    let id_b = db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), token_b, "text/plain", payload)
        .await.unwrap();
    assert_eq!(id_b, None, "a rotated token dedupes into the existing row");
    let stored = db::raw_cache::latest_raw_for_url(&pool, "iniciativas", faked).await.unwrap()
        .expect("both tokens key the same row under path=FAKE");
    assert_eq!(stored.id, id_a, "the reused row is the first one, no second row");
    assert_eq!(count(&pool, "raw_fetch").await, 1, "exactly one row for one content");
    let other = db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), token_b, "text/plain", "[]")
        .await.unwrap().expect("new content under the same faked url inserts a second row");
    assert_ne!(other, id_a, "the content-hash leg of the key distinguishes payloads");
    assert_eq!(count(&pool, "raw_fetch").await, 2, "two payloads, two rows");
}

#[tokio::test]
async fn capture_time_redaction_fakes_tokens_at_both_db_writers() {
    let Some(pool) = scratch_pool("redact").await else { return };
    let live = "https://app.parlamento.pt/webutils/docs/doc.txt?path=ROTATING&fich=IniciativasXVII_json.txt";
    let faked = "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=IniciativasXVII_json.txt";
    db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), live, "text/plain", "[{}]").await.unwrap();
    let stored = db::raw_cache::latest_raw_for_url(&pool, "iniciativas", faked).await.unwrap()
        .expect("stored under the redacted key");
    assert_eq!(stored.source_url, faked, "raw_fetch keeps no live token (FR-8)");
    assert_eq!(stored.payload, "[{}]", "the payload body itself is never redacted");
    db::upsert_freshness(&pool, "iniciativas", "XVII", live, 1, &serde_json::json!({"x": 1})).await.unwrap();
    let rows = db::dataset_freshness(&pool).await.unwrap();
    assert_eq!(rows[0].source_url, faked, "meta serves the redacted source_url (§5.9)");
}

/// meta serves ONLY the faked source_url: with a LIVE token seeded through
/// `upsert_freshness`, the composed router (built exactly as
/// `golden_response.rs` serves it) must return `datasets[].source_url` in the
/// `path=FAKE` form — the live token must appear nowhere in the body (§5.9).
#[tokio::test]
async fn meta_serves_only_the_faked_source_url() {
    let Some(pool) = scratch_pool("redact_meta").await else { return };
    let live = "https://app.parlamento.pt/webutils/docs/doc.xml?path=ROTATING&fich=InformacaoBaseXVII_json.txt";
    let faked = "https://app.parlamento.pt/webutils/docs/doc.xml?path=FAKE&fich=InformacaoBaseXVII_json.txt";
    db::upsert_freshness(&pool, "legislaturas", "XVII", live, 1, &serde_json::json!({"x": 1})).await.unwrap();
    let schema = SchemaState::new();
    schema.set_ready();
    let state = AppState { pool, schema };
    let response = ptrack_backend::api::root_router(state)
        .oneshot(Request::builder().uri("/api/v1/meta").body(Body::empty()).unwrap())
        .await.unwrap();
    assert_eq!(response.status(), StatusCode::OK, "meta over a ready scratch DB");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert!(!bytes.as_ref().windows(8).any(|w| w == b"ROTATING"), "no live token anywhere in the meta body");
    let datasets = body.pointer("/data/datasets").and_then(serde_json::Value::as_array)
        .expect("meta carries data.datasets[]");
    assert_eq!(datasets.len(), 1);
    assert_eq!(datasets[0]["source_url"], faked, "meta serves the faked source_url (§5.9)");
}

#[tokio::test]
async fn wipe_guard_refuses_a_zero_row_replace_of_live_data() {
    let Some(pool) = helpers::core_pool("wipe").await else { return };
    let empty = rows::prepared(Dataset::Initiatives, rows::initiatives_empty());
    let err = match empty.guard_wipe(&pool).await {
        Err(err) => err,
        Ok(()) => panic!("the wipe guard must refuse"),
    };
    assert!(matches!(err, IngestError::ZeroRows(_)), "{err}");
    assert_eq!(count(&pool, "initiatives").await, 1, "the served snapshot is untouched");
}

#[tokio::test]
async fn one_fk_failure_rolls_back_the_whole_replace() {
    let Some(pool) = helpers::ballots_pool("allorno").await else { return };
    let dangling = rows::initiatives_dangling();
    assert!(rows::prepared(Dataset::Initiatives, dangling).replace(&pool, false).await.is_err());
    assert_eq!(count(&pool, "initiatives").await, 1, "no partial replace");
    assert_eq!(count(&pool, "ballots").await, 1, "the failed ballot was rolled back");
    assert_eq!(count(&pool, "roll_calls").await, 1);
}
