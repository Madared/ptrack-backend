//! Golden-response replay (t1b-english-naming AC3), frozen per the
//! tech-lead golden policy (`tests/golden/POLICY.md`, 2026-11-24).
//!
//! `tests/golden/before/*.json` are the 10 response bodies captured at
//! re-capture from the committed seed `tests/golden/seed/golden_seed.sql.gz`
//! (`tests/golden/provenance.json` records `data_as_of`, the capture commit
//! and per-table counts) — never from a live-ingested DB.
//!
//! Both gated tests share one guard (`state::golden_state`, POLICY R3): they
//! run only when `PTRACK_DB_TESTING=1` AND `PTRACK_GOLDEN_DSN` reaches a DB
//! restored from the seed whose state matches `provenance.json`. Every other
//! case self-skips with a printed reason — DSN unset (then no database is
//! dialed at all), target unreachable, or state mismatch — so the golden path
//! never panics (no 101), never migrates and never touches the live `ptrack`.
//! Only a state-matched reachable DB may hard-fail (101). The old claim that the shape gate is data-independent
//! is withdrawn (POLICY R3): array lengths and null-vs-value typings move
//! with the rows, so determinism comes from the frozen seed, not from a
//! loosened gate — `shape()` stays strict.
//!
//! Anti-vacuity survives without a DB (they run in every `cargo test`):
//! `replay_detects_a_renamed_wire_field`, `replay_detects_a_dropped_wire_key`
//! and `golden_baseline_manifest_is_coherent`.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use ptrack_backend::state::AppState;
use serde_json::Value;
use tower::ServiceExt;

#[path = "golden/state.rs"]
mod state;

use state::golden_state;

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

/// The strict AC3 byte gate. The state guard already proved the target DB
/// is the captured baseline, so any diff here is a real wire/body move.
#[tokio::test]
async fn golden_bodies_replay_byte_identically() {
    let Some(state) = golden_state().await else { return };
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

/// POLICY R3: the committed manifest matches the committed artifacts — it
/// parses, pins every baseline count, points at a real seed file, and shares
/// one `data_as_of` with every captured body. DB-free; runs in every
/// `cargo test`, so the gate can never go vacuous unnoticed.
#[test]
fn golden_baseline_manifest_is_coherent() {
    let manifest = state::provenance();
    let expected_as_of = manifest["data_as_of"].as_str().expect("manifest data_as_of");
    assert!(!expected_as_of.is_empty(), "manifest data_as_of is set");
    assert!(
        manifest["capture_commit"].as_str().is_some_and(|c| c.len() == 40),
        "manifest records the 40-hex capture commit"
    );
    let counts = manifest["counts"].as_object().expect("manifest counts object");
    for table in state::TABLES {
        assert!(counts.contains_key(table), "manifest counts lack {table}");
        assert!(counts[table].as_i64().is_some_and(|n| n >= 0),
            "manifest count of {table} is a non-negative integer");
    }
    let seed = format!("{}/tests/golden/seed/golden_seed.sql.gz", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&seed).unwrap_or_else(|e| panic!("{seed}: {e}"));
    assert!(bytes.starts_with(&[0x1f, 0x8b]), "seed artifact is gzip");
    let derived = state::seed_copy_counts().unwrap_or_else(|e| panic!("{e}"));
    for table in state::TABLES {
        let want = counts[table].as_i64().expect("manifest count is an integer");
        let got = derived[table];
        assert_eq!(got, want,
            "provenance counts[{table}] = {want} but the seed dump has {got} COPY tuples");
    }
    for (stem, _) in CASES {
        assert_eq!(data_as_of(&golden(stem)).as_deref(), Some(expected_as_of),
            "{stem}: body data_as_of must match the manifest");
    }
}
