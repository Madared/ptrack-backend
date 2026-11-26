//! Contract §1 content type (phase-6 defect D2): every JSON body — the
//! FR-2 2xx envelope and the FR-3 error model alike — is served as
//! `application/json; charset=utf-8`. Hermetic (no Postgres needed): the
//! error half runs through `api::root_router` at the unreachable test DSN,
//! proving the layer is wired there; the 2xx half drives the envelope
//! constructor through the same `content_type::add_charset` layer. A live
//! 2xx is asserted in `tests/api_contract.rs`.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header::CONTENT_TYPE};
use ptrack_backend::api::{content_type, envelope};
use ptrack_backend::state::AppState;
use tower::ServiceExt;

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
    let attribution = envelope::Attribution {
        source_name: "Assembleia da República",
        source_url: envelope::SOURCE_URL,
        data_as_of: envelope::EMPTY_DATA_AS_OF.to_string(),
    };
    let app = axum::Router::new()
        .route(
            "/probe",
            axum::routing::get(|| async { envelope::ok(serde_json::json!({ "probe": true }), attribution) }),
        )
        .layer(axum::middleware::from_fn(content_type::add_charset));
    let response = app
        .oneshot(Request::builder().uri("/probe").body(Body::empty()).expect("valid request"))
        .await
        .expect("infallible service");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], content_type::JSON_UTF8, "2xx envelope (§2)");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    envelope::assert_envelope(&serde_json::from_slice(&bytes).expect("json"));
}
