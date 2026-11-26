//! `api` bounded context: the HTTP serving path (contract producer).
//! Owned by t2. `api_router` is the `/api/v1` surface; `root_router` is what
//! `main.rs` serves: the versioned nest behind the A1 schema gate, the
//! ops-only `/readyz` probe, FR-3-shaped rejections, and frontend CORS.
//! t3/t4 fill their own stub files — this file never changes for them.

pub mod content_type;
pub mod cors;
pub mod deputies;
pub mod envelope;
pub mod error;
pub mod gate;
pub mod initiatives;
pub mod meta;
pub mod pagination;
pub mod reference;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::middleware::{self, from_fn_with_state};
use axum::routing::get;

use crate::api::error::ApiError;
use crate::db;
use crate::state::AppState;

/// Api_router assembles the versioned surface (contract §6). Stub mounts for
/// t3/t4 are merged here so every documented path exists from day one; the
/// owners replace stub bodies in their own files only.
pub fn api_router() -> Router<AppState> {
    Router::new()
        .route("/meta", get(meta::meta))
        .merge(reference::router())
        .merge(deputies::router())
        .merge(initiatives::router())
}

/// Readz is the ops health probe (contract §5.10): 200 **iff** the schema
/// flag is set AND `SELECT 1` passes (A1 §4) — never 200 before the schema
/// exists, 503 when the DB is lost after boot (flag true, probe fails),
/// recovery without restart. Status-only by contract, hence no FR-2 envelope.
async fn readyz(State(state): State<AppState>) -> Result<StatusCode, ApiError> {
    if !state.schema.ready() {
        return Err(ApiError::Unavailable);
    }
    db::probe(&state.pool).await?;
    Ok(StatusCode::OK)
}

/// Root_router builds the served app.
///
/// Layer order (outermost last): the charset layer rewrites every JSON
/// `content-type` to the contract §1 `application/json; charset=utf-8`;
/// CORS answers `/api/v1` preflights before the gate could 503 them; the
/// gate wraps the whole `/api/v1` nest via
/// `.layer` — not `.route_layer`, which axum 0.8 does NOT apply to router
/// fallbacks — so unknown `/api/v1` paths are gated (503 before routing,
/// A1 §3) and, once ready, still answer the FR-3 `not_found` shape (§3).
/// The root-level fallback/method-not-allowed pair keeps every rejection
/// JSON: HTML error bodies are structurally impossible.
pub fn root_router(state: AppState) -> Router {
    let api = api_router()
        .fallback(|| async { ApiError::NotFound })
        .method_not_allowed_fallback(|| async { ApiError::MethodNotAllowed })
        .layer(from_fn_with_state(state.clone(), gate::require_schema));
    Router::new()
        .route("/readyz", get(readyz))
        .nest("/api/v1", api)
        .fallback(|| async { ApiError::NotFound })
        .method_not_allowed_fallback(|| async { ApiError::MethodNotAllowed })
        .layer(cors::layer())
        .layer(middleware::from_fn(content_type::add_charset))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::root_router;
    use crate::state::{AppState, SchemaState, TEST_DSN};
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use std::time::Duration;
    use tower::ServiceExt;

    async fn get_status(state: AppState, uri: &str) -> StatusCode {
        root_router(state)
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("valid request"),
            )
            .await
            .expect("infallible router")
            .status()
    }

    /// Deterministic 503 test moved from `src/router.rs` (commit 1489d80),
    /// unchanged in intent: the pool points at a guaranteed-unreachable
    /// Postgres (port 1 is never served) and no env vars are mutated, so
    /// the 503 path holds even when a live database exists (A1 §8).
    #[tokio::test]
    async fn readyz_returns_503_without_live_database() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(Duration::from_secs(1))
            .connect_lazy(TEST_DSN)
            .expect("test DSN parses");
        let state = AppState {
            pool,
            schema: SchemaState::new(),
        };

        // Pool points at an unreachable Postgres => 503 gracefully.
        assert_eq!(
            get_status(state, "/readyz").await,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    /// A1 §4/§8: schema flag set but database lost after boot — the probe
    /// alone must 503 `/readyz` (no restart, no false 200).
    #[tokio::test]
    async fn readyz_returns_503_when_db_lost_after_boot() {
        assert_eq!(
            get_status(AppState::test_state_ready(), "/readyz").await,
            StatusCode::SERVICE_UNAVAILABLE
        );
    }

    /// A1 §3: while the schema is not ready, EVERY `/api/v1` request —
    /// including unknown paths, before routing — is a 503, not a 404.
    #[tokio::test]
    async fn gate_answers_503_for_all_api_paths_until_schema_ready() {
        for uri in ["/api/v1/meta", "/api/v1/no-such-path", "/api/v1"] {
            assert_eq!(
                get_status(AppState::test_state(), uri).await,
                StatusCode::SERVICE_UNAVAILABLE,
                "{uri} must be gated while schema is not ready"
            );
        }
    }
}
