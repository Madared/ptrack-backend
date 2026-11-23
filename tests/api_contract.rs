//! t2 contract-core integration suite: envelope/error/pagination/CORS/meta
//! and A1 gate semantics over `api::root_router` — hermetic (lazy pool at
//! the unreachable test DSN, no env mutation, green without Postgres) plus
//! a PTRACK_DB_TESTING=1-gated live-DB section (spec AC3–AC5, AC6, AC8).

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode};
use ptrack_backend::api::{cors, envelope};
use ptrack_backend::state::AppState;
use serde_json::Value;
use tower::ServiceExt;

const ACAO: &str = "access-control-allow-origin";

async fn send(state: AppState, method: Method, uri: &str, hdrs: Vec<(&str, &str)>) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (k, v) in hdrs {
        builder = builder.header(k, v);
    }
    let response = ptrack_backend::api::root_router(state)
        .oneshot(builder.body(Body::empty()).expect("valid request"))
        .await
        .expect("infallible service");
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn code(json: &Value) -> &str {
    json["error"]["code"].as_str().unwrap_or("<missing>")
}

fn not_html(json: &Value) {
    assert!(!json.to_string().starts_with('<'), "no HTML bodies (§3)");
}

// ---- A1 gate + FR-3 shapes -------------------------------------------------

#[tokio::test]
async fn gated_api_returns_503_fr3_json_everywhere() {
    for uri in ["/api/v1/meta", "/api/v1/nope", "/api/v1"] {
        let (status, headers, json) = send(AppState::test_state(), Method::GET, uri, vec![]).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{uri}");
        assert_eq!(code(&json), "service_unavailable", "{uri}");
        assert!(json["error"].get("details").is_none(), "503 has no details");
        assert_eq!(headers[axum::http::header::CONTENT_TYPE], "application/json");
        not_html(&json);
    }
}

#[tokio::test]
async fn ready_but_unreachable_db_yields_503_not_500() {
    // Pool-acquire timeout maps to service_unavailable (FR-3, NFR-10).
    let (status, _, json) = send(AppState::test_state_ready(), Method::GET, "/api/v1/meta", vec![]).await;
    assert_eq!((status, code(&json)), (StatusCode::SERVICE_UNAVAILABLE, "service_unavailable"));
}

#[tokio::test]
async fn ready_router_answers_fr3_shapes_for_unknown_path_and_method() {
    let s = AppState::test_state_ready();
    let (status, _, json) = send(s.clone(), Method::GET, "/api/v1/nope", vec![]).await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"));
    // POST a GET-only endpoint: 405 with JSON body, never empty/HTML (§3).
    let (status, headers, json) = send(s.clone(), Method::POST, "/api/v1/meta", vec![]).await;
    assert_eq!((status, code(&json)), (StatusCode::METHOD_NOT_ALLOWED, "invalid_parameter"));
    assert_eq!(headers[axum::http::header::CONTENT_TYPE], "application/json");
    // Root scope: /readyz is GET-only; unknown root paths 404; /hello is gone.
    let (status, _, json) = send(s.clone(), Method::POST, "/readyz", vec![]).await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(code(&json), "invalid_parameter");
    let (status, _, json) = send(s, Method::GET, "/hello", vec![]).await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"));
}

#[tokio::test]
async fn stub_mounts_answer_404_not_found_when_ready() {
    // t2 pre-created paths exist; t4's body is still a stub (AC: not_found
    // shape). t3's mounts are live: with a ready schema and an unreachable
    // DB they answer the FR-3 503 instead — see api_deputados tests.
    let (status, _, json) = send(AppState::test_state_ready(), Method::GET, "/api/v1/iniciativas", vec![]).await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"));
    for path in ["/api/v1/legislaturas", "/api/v1/partidos", "/api/v1/deputados", "/api/v1/deputados/x", "/api/v1/deputados/x/votos"] {
        let (status, _, json) = send(AppState::test_state_ready(), Method::GET, path, vec![]).await;
        assert_eq!((status, code(&json)), (StatusCode::SERVICE_UNAVAILABLE, "service_unavailable"), "{path}");
    }
}

// ---- Pagination (FR-4) on the paginated stub mounts ------------------------

#[tokio::test]
async fn pagination_matrix_rejects_bad_params_on_list_mounts() {
    let cases = [
        ("page_size=101", "page_size", "must be <= 100"),
        ("page_size=0", "page_size", "must be >= 1"),
        ("page_size=-1", "page_size", "must be an integer >= 1"),
        ("page=0", "page", "must be >= 1"),
        ("page=abc", "page", "must be an integer >= 1"),
    ];
    for (query, field, message) in cases {
        let (status, _, json) = send(AppState::test_state_ready(), Method::GET, &format!("/api/v1/deputados?{query}"), vec![]).await;
        assert_eq!((status, code(&json)), (StatusCode::BAD_REQUEST, "invalid_parameter"), "{query}");
        let details = json["error"]["details"].as_array().expect("details on 400");
        assert_eq!((details[0]["field"].as_str(), details[0]["message"].as_str()), (Some(field), Some(message)), "{query}");
    }
}

#[tokio::test]
async fn valid_pagination_params_pass_validation_on_list_mounts() {
    // page=999999 is legal: validation passes and the stub answers its 404
    // (real lists return 200 [] — proven live in api_deputados; t2 unit-
    // tests the meta() math). Kept on the t4 stub mount for the 404 proof.
    for query in ["page=1", "page_size=100", "page=999999", "page=2&page_size=100"] {
        let (status, _, json) = send(AppState::test_state_ready(), Method::GET, &format!("/api/v1/iniciativas?{query}"), vec![]).await;
        assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"), "{query} validated through");
    }
}

// ---- CORS (§1) --------------------------------------------------------------

#[tokio::test]
async fn preflight_from_configured_origin_is_granted_get_only() {
    let origin = cors::frontend_origin();
    let (status, headers, _) = send(
        AppState::test_state(), // gate is irrelevant to CORS answers
        Method::OPTIONS,
        "/api/v1/meta",
        vec![("origin", &origin), ("access-control-request-method", "GET")],
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get(ACAO).and_then(|v| v.to_str().ok()), Some(origin.as_str()));
    let methods = headers["access-control-allow-methods"].to_str().expect("methods");
    assert!(methods.contains("GET") && !methods.contains("POST"), "GET only: {methods}");
    assert!(headers.get("access-control-allow-credentials").is_none(), "no credentials (§1)");
}

#[tokio::test]
async fn foreign_and_missing_origins_get_no_allow_origin() {
    let (status, headers, _) = send(AppState::test_state_ready(), Method::GET, "/api/v1/meta", vec![("origin", "https://evil.example")]).await;
    assert_eq!(headers.get(ACAO), None, "evil.example must not be granted");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "status is DB state, not CORS");
    let (_, headers, _) = send(AppState::test_state(), Method::GET, "/api/v1/meta", vec![]).await;
    assert_eq!(headers.get(ACAO), None, "no Origin => no CORS headers");
}

#[tokio::test]
async fn post_is_rejected_with_fr3_shape() {
    let (status, _, json) = send(AppState::test_state_ready(), Method::POST, "/api/v1/meta", vec![]).await;
    assert_eq!((status, code(&json)), (StatusCode::METHOD_NOT_ALLOWED, "invalid_parameter"));
}

// ---- Live DB (gated; AC4 + §7.3 freshness) ----------------------------------

#[tokio::test]
async fn live_readyz_200_and_full_meta_shape() {
    let Some(state) = live_state().await else { return };
    let (status, _, _) = send(state.clone(), Method::GET, "/readyz", vec![]).await;
    assert_eq!(status, StatusCode::OK, "live DB + ready schema => 200");

    let (status, _, json) = send(state.clone(), Method::GET, "/api/v1/meta", vec![]).await;
    assert_eq!(status, StatusCode::OK);
    envelope::assert_envelope(&json);
    let d = &json["data"];
    assert_eq!((d["service"].as_str(), d["api_version"].as_str()), (Some("ptrack-api"), Some("v1")));
    assert_eq!(d["attribution"]["source_name"], "Assembleia da República");
    assert!(d["datasets"].is_array() && d["filters"]["iniciativas"]["tipo"].is_array());
    assert_eq!(d["filters"]["iniciativas_searchable_fields"], serde_json::json!(["title", "number"]));
    assert_eq!(d["filters"]["deputados_searchable_fields"], serde_json::json!(["name"]));
    assert!(json["meta"].get("pagination").is_none(), "/meta is not a list (§5.9)");

    // §7.3: data_as_of is ingestion time — identical 2 s apart, never now().
    let first = json["meta"]["attribution"]["data_as_of"].as_str().expect("data_as_of").to_string();
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let (_, _, again) = send(state, Method::GET, "/api/v1/meta", vec![]).await;
    let second = again["meta"]["attribution"]["data_as_of"].as_str().expect("data_as_of");
    assert_eq!(first, second, "data_as_of must not move between requests");
    let parsed = chrono::DateTime::parse_from_rfc3339(second).expect("ISO 8601 UTC");
    let age = chrono::Utc::now().signed_duration_since(parsed.with_timezone(&chrono::Utc));
    assert!(age.num_minutes() >= -1, "data_as_of must not be in the future");
}

/// Builds a ready state on the real (migrated) pool when the gate env is on.
async fn live_state() -> Option<AppState> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping live-DB /meta test (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "postgres://localhost/ptrack".into());
    let pool = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_secs(3))
        .connect_lazy(&url)
        .expect("live DSN parses");
    ptrack_backend::db::run_migrations(&pool).await.expect("migrations apply");
    let state = AppState { pool, schema: ptrack_backend::state::SchemaState::new() };
    state.schema.set_ready();
    Some(state)
}
