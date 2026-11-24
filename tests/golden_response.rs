//! Golden-response replay (t1b-english-naming AC3).
//!
//! `tests/golden/before/*.json` are response bodies captured from the live
//! dataset BEFORE the English-identifier sweep, served by the pre-sweep code
//! at this item's merge base (`e338bdb`). The sweep renames identifiers only
//! (spec rule 1: "data and wire shape must not move"), so the same requests
//! over the same rows must reproduce the same bytes.
//!
//! Two gates, split so neither can lie:
//!
//! - `golden_body_shapes_replay_identically` — always runs against the live
//!   DB. Compares key sets, nesting and value TYPES (never data values), so
//!   re-ingesting real data cannot break it, while a DTO field renamed
//!   without its `#[serde(rename)]` always does (proved by
//!   `replay_detects_a_renamed_wire_field`).
//! - `golden_bodies_replay_byte_identically` — the strict AC3 check. Runs
//!   when the target database is still at the captured data state (same
//!   `data_as_of`), comparing full bodies byte-for-byte. Point it at a
//!   restored pre-sweep snapshot with `PTRACK_GOLDEN_DSN`; against a
//!   re-ingested live DB it reports why it skipped instead of loosening the
//!   comparison. (N1) The target DB's `ingestion_freshness.source_url` must
//!   additionally use `path=FAKE` redaction — a restored snapshot alone does
//!   not make the bytes match. Both paths were executed at sweep time: 10/10 bodies
//!   byte-identical (pre-sweep code on the snapshot vs post-sweep code on the
//!   same rows migrated by 0060).
//!
//! Gated on `PTRACK_DB_TESTING=1` like the other live-DB suites.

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

/// Live state, shape gate; `PTRACK_GOLDEN_DSN` targets a snapshot instead.
const DEFAULT_DSN: &str = "postgres://localhost/ptrack";

/// Loads a captured body from `tests/golden/before/`.
fn golden(stem: &str) -> Value {
    let path = format!("{}/tests/golden/before/{stem}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("golden body is JSON")
}

/// Shape of a body: keys, nesting, value types — never the data values.
fn shape(value: &Value) -> Value {
    match value {
        Value::Array(items) => Value::Array(items.iter().map(shape).collect()),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), shape(v))).collect()),
        other => Value::String(type_name(other).to_string()),
    }
}

/// Contract-facing type name of a JSON scalar, for the shape gate.
fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// `data_as_of` of a body, wherever that endpoint carries it (§5.9 vs §7).
fn data_as_of(body: &Value) -> Option<String> {
    body.pointer("/meta/attribution/data_as_of")
        .or_else(|| body.pointer("/data/attribution/data_as_of"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

/// Short prefix of a body for a failure message.
fn short(value: &Value) -> String {
    value.to_string().chars().take(400).collect()
}

/// Serves one request through the composed router, returning status + body.
async fn serve(state: AppState, uri: &str) -> (StatusCode, Value) {
    let response = ptrack_backend::api::root_router(state)
        .oneshot(Request::builder().uri(uri).body(Body::empty()).expect("request"))
        .await
        .expect("service");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// Ready state on the golden target DB (default: the live `ptrack` DB).
async fn golden_state() -> Option<AppState> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping golden replay (set PTRACK_DB_TESTING=1 for the live DB)");
        return None;
    }
    let dsn = std::env::var("PTRACK_GOLDEN_DSN").unwrap_or_else(|_| DEFAULT_DSN.to_string());
    let pool = sqlx::PgPool::connect(&dsn).await.expect("golden DB");
    ptrack_backend::db::run_migrations(&pool).await.expect("migrations");
    let schema = SchemaState::new();
    schema.set_ready();
    Some(AppState { pool, schema })
}

#[tokio::test]
async fn golden_body_shapes_replay_identically() {
    let Some(state) = golden_state().await else { return };
    let mut diffs: Vec<String> = Vec::new();
    for (stem, uri) in CASES {
        let (status, after) = serve(state.clone(), uri).await;
        if status != StatusCode::OK {
            diffs.push(format!("{stem}: HTTP {status} for {uri}"));
            continue;
        }
        let (before, after) = (shape(&golden(stem)), shape(&after));
        if before != after {
            diffs.push(format!("{stem}: shape moved\n  before: {before}\n  after:  {after}"));
        }
    }
    assert!(diffs.is_empty(), "golden shape diffs:\n{}", diffs.join("\n"));
}

#[tokio::test]
async fn golden_bodies_replay_byte_identically() {
    let Some(state) = golden_state().await else { return };
    let captured = data_as_of(&golden("partidos")).expect("golden carries data_as_of").to_string();
    let (_, live) = serve(state.clone(), "/api/v1/partidos").await;
    if data_as_of(&live).as_deref() != Some(captured.as_str()) {
        eprintln!(
            "strict golden replay SKIPPED: target DB data_as_of {:?} != captured {captured} — \
             the rows moved since the pre-sweep capture (re-ingest). Restore the pre-sweep \
             snapshot and set PTRACK_GOLDEN_DSN to run the strict comparison.",
            data_as_of(&live)
        );
        return;
    }
    let mut diffs: Vec<String> = Vec::new();
    for (stem, uri) in CASES {
        let (_, after) = serve(state.clone(), uri).await;
        let before = golden(stem);
        if before != after {
            diffs.push(format!("{stem}: body moved\n  before: {}\n  after:  {}", short(&before), short(&after)));
        }
    }
    assert!(diffs.is_empty(), "golden replay diffs:\n{}", diffs.join("\n"));
}

/// AC3 mutation check: the replay is not vacuous — a field renamed without
/// its `#[serde(rename)]` (spec failure path 1) fails the shape gate.
#[test]
fn replay_detects_a_renamed_wire_field() {
    let before = golden("initiative_votos");
    let leaked = before.to_string().replace("\"deputado_id\":", "\"deputy_id\":");
    assert_ne!(leaked, before.to_string(), "fixture must carry the §5.8 key");
    let after: Value = serde_json::from_str(&leaked).expect("mutated body parses");
    assert_ne!(shape(&before), shape(&after), "a wire-key leak must fail the replay");
}

/// AC3 mutation check: the shape gate is not blind to a dropped key.
#[test]
fn replay_detects_a_dropped_wire_key() {
    let before = golden("deputy_detail");
    let mut leaked = before.clone();
    leaked["data"]
        .as_object_mut()
        .expect("detail object")
        .remove("legislatura_id");
    assert_ne!(shape(&before), shape(&leaked), "a missing frozen key must fail the replay");
}
