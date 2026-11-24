//! Golden-response replay (t1b-english-naming AC3).
//!
//! `tests/golden/before/*.json` are the response bodies captured from the
//! LIVE `ptrack` database before the English-identifier sweep ran. The sweep
//! renames identifiers only (rule 1: "data and wire shape must not move"), so
//! replaying the same endpoints over the same rows must reproduce them.
//!
//! Two fields are ingestion bookkeeping rather than response shape, and move
//! whenever data is re-ingested: `meta.attribution.data_as_of` and
//! `meta.datasets[].last_updated` (both MAX over `ingestion_freshness`).
//! They are normalized out; everything else is compared exactly, including
//! key sets, so a DTO field renamed without its `#[serde(rename)]` fails here
//! (see `complaint_*` mutation checks below).
//!
//! Runs only with `PTRACK_DB_TESTING=1` (live, populated DB), matching the
//! gating convention of the other live suites.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ptrack_backend::state::{AppState, SchemaState};
use serde_json::Value;
use tower::ServiceExt;

/// One captured §5.x surface: golden file stem, request URI.
const CASES: [(&str, &str); 10] = [
    ("deputados_list", "/api/v1/deputados?page_size=5"),
    ("deputados_search", "/api/v1/deputados?q=silva&page_size=3"),
    ("deputy_detail", "/api/v1/deputados/7408"),
    ("deputy_votos", "/api/v1/deputados/7408/votos?page_size=5"),
    ("iniciativas_list", "/api/v1/iniciativas?q=zzzzzz&page_size=5"),
    ("initiative_detail", "/api/v1/iniciativas/315037"),
    ("initiative_votos", "/api/v1/iniciativas/315037/votos?page_size=10"),
    ("legislaturas", "/api/v1/legislaturas"),
    ("partidos", "/api/v1/partidos"),
    ("meta", "/api/v1/meta"),
];

const LIVE_DSN: &str = "postgres://localhost/ptrack";

/// Loads a captured body from `tests/golden/before/`.
fn golden(stem: &str) -> Value {
    let path = format!(
        "{}/tests/golden/before/{stem}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("golden body is JSON")
}

/// Drops the ingestion-bookkeeping timestamps from a body, in place.
fn normalize(body: &mut Value) {
    if let Some(attribution) = body.pointer_mut("/meta/attribution") {
        attribution.as_object_mut().map(|o| o.remove("data_as_of"));
    }
    let Some(datasets) = body.pointer_mut("/data/datasets").and_then(Value::as_array_mut) else {
        return;
    };
    for row in datasets {
        row.as_object_mut().map(|o| o.remove("last_updated"));
    }
}

/// Serves one request through the composed router, returning the full body.
async fn serve(state: AppState, uri: &str) -> (StatusCode, Value) {
    let response = ptrack_backend::api::root_router(state)
        .oneshot(Request::builder().uri(uri).body(Body::empty()).expect("request"))
        .await
        .expect("service");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Live, migrated, ready state on the populated DB (no fixture seeding: the
/// point of AC3 is the real rows).
async fn live_state() -> Option<AppState> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping golden replay (set PTRACK_DB_TESTING=1 for the live DB)");
        return None;
    }
    let pool = sqlx::PgPool::connect(LIVE_DSN).await.expect("live DB");
    // Second boot applies nothing: `_sqlx_migrations` guards 0060 (AC6).
    ptrack_backend::db::run_migrations(&pool).await.expect("migrations");
    let schema = SchemaState::new();
    schema.set_ready();
    Some(AppState { pool, schema })
}

#[tokio::test]
async fn golden_bodies_replay_identically_after_the_sweep() {
    let Some(state) = live_state().await else { return };
    let mut failures: Vec<String> = Vec::new();
    for (stem, uri) in CASES {
        let (status, mut after) = serve(state.clone(), uri).await;
        let mut before = golden(stem);
        normalize(&mut before);
        normalize(&mut after);
        if status != StatusCode::OK {
            failures.push(format!("{stem}: HTTP {status} for {uri}"));
            continue;
        }
        if before != after {
            failures.push(format!(
                "{stem}: body moved — before {} bytes, after {} bytes\n  before: {}\n  after:  {}",
                golden(stem).to_string().len(),
                after.to_string().len(),
                short(&before),
                short(&after)
            ));
        }
    }
    assert!(failures.is_empty(), "golden replay diffs:\n{}", failures.join("\n"));
}

fn short(value: &Value) -> String {
    let text = value.to_string();
    text.chars().take(400).collect()
}

/// AC3 mutation check 1: the replay is not vacuous — a DTO field renamed
/// without its `#[serde(rename)]` (the leak the spec lists as failure path 1)
/// is caught.
#[test]
fn replay_detects_a_renamed_wire_field() {
    let mut before = golden("initiative_votos");
    normalize(&mut before);
    let leaked = before.to_string().replace("\"deputado_id\":", "\"deputy_id\":");
    assert_ne!(leaked, before.to_string(), "fixture must carry the §5.8 key");
    let after: Value = serde_json::from_str(&leaked).expect("mutated body parses");
    assert_ne!(before, after, "a wire-key leak must fail the replay");
}

/// AC3 mutation check 2: normalization is narrow — only the two ingestion
/// timestamps are tolerated, never a data value.
#[test]
fn normalization_tolerates_only_ingestion_timestamps() {
    let mut before = golden("deputados_list");
    let mut after = golden("deputados_list");
    normalize(&mut before);
    normalize(&mut after);
    assert_eq!(before, after, "same body, timestamps dropped: equal");
    after["data"][0]["name"] = Value::String("Renamed For Test".into());
    assert_ne!(before, after, "a value change is never normalized away");
}
