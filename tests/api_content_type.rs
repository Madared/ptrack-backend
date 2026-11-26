//! Contract §1 content type (phase-6 defect D2): every JSON body — the
//! FR-2 2xx envelope and the FR-3 error model alike — is served as
//! `application/json; charset=utf-8`, and nothing else is rewritten.
//! Hermetic (no Postgres needed): the error half runs through
//! `api::root_router` at the unreachable test DSN, proving the layer is
//! wired there; the probe half drives envelope, 204 and non-JSON
//! responses through the same `content_type::add_charset` layer (DEFECT-1
//! pass-through guard). A live 2xx is asserted in `tests/api_contract.rs`.

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header::CONTENT_TYPE};
use axum::response::Response;
use ptrack_backend::api::{content_type, envelope};
use ptrack_backend::state::AppState;
use tower::ServiceExt;

/// Media type a non-JSON probe sets; the layer must leave it byte-identical.
const TEXT_MEDIA: &str = "text/plain; charset=utf-8";

/// Probe_get requests `path` against the probe router once.
async fn probe_get(path: &str) -> Response {
    probe_router()
        .oneshot(Request::builder().uri(path).body(Body::empty()).expect("valid request"))
        .await
        .expect("infallible service")
}

/// Probe_router serves one endpoint per §1 behaviour — a JSON envelope, a
/// body-less 204 and a non-JSON media type — behind the charset layer.
fn probe_router() -> Router {
    let attribution = envelope::Attribution {
        source_name: "Assembleia da República",
        source_url: envelope::SOURCE_URL,
        data_as_of: envelope::EMPTY_DATA_AS_OF.to_string(),
    };
    Router::new()
        .route(
            "/probe",
            axum::routing::get(|| async { envelope::ok(serde_json::json!({ "probe": true }), attribution) }),
        )
        .route("/no-content", axum::routing::get(|| async { StatusCode::NO_CONTENT }))
        .route("/text", axum::routing::get(text_probe))
        .layer(axum::middleware::from_fn(content_type::add_charset))
}

/// Text_probe answers with a non-JSON media type the layer must not touch.
async fn text_probe() -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, TEXT_MEDIA)
        .body(Body::from("plain"))
        .expect("valid response")
}

#[tokio::test]
async fn error_model_response_carries_the_utf8_charset() {
    let response = ptrack_backend::api::root_router(AppState::test_state())
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/v1/meta")
                .body(Body::empty())
                .expect("valid request"),
        )
        .await
        .expect("infallible service");
    // The schema gate answers 503 (DB down) — still the FR-3 JSON model.
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()[CONTENT_TYPE], content_type::JSON_UTF8, "error model (§3)");
}

#[tokio::test]
async fn envelope_2xx_carries_the_utf8_charset() {
    let response = probe_get("/probe").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], content_type::JSON_UTF8, "2xx envelope (§2)");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    envelope::assert_envelope(&serde_json::from_slice(&bytes).expect("json"));
}

/// DEFECT-1 guard: the layer rewrites ONLY the bare JSON media type — a
/// body-less 204 gains no content-type at all and a non-JSON media type
/// passes through byte-identical (a stamp-everything mutant fails both).
#[tokio::test]
async fn non_json_and_bodyless_responses_pass_through_unchanged() {
    let no_content = probe_get("/no-content").await;
    assert_eq!(no_content.status(), StatusCode::NO_CONTENT);
    assert!(
        no_content.headers().get(CONTENT_TYPE).is_none(),
        "204 must gain no content-type (status-only answer)"
    );

    let text = probe_get("/text").await;
    assert_eq!(text.status(), StatusCode::OK);
    assert_eq!(text.headers()[CONTENT_TYPE], TEXT_MEDIA, "non-JSON media type must pass through unchanged");
}
