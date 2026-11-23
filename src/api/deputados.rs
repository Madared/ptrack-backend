//! `api::deputados` — `GET /deputados`, `/deputados/{id}`,
//! `/deputados/{id}/votos` (§5.3–§5.5). Stub mount created by t2 so t3
//! fills this file only and never edits `api/mod.rs`.
//!
//! Routing note (t3): axum 0.8 / matchit 0.8 allow static and templated
//! paths to overlap (`/deputados` vs `/deputados/{id}`); static wins.

use axum::Router;
use axum::routing::any;

use crate::api::error::ApiError;
use crate::api::pagination::PageParams;
use crate::state::AppState;

/// Not_ready answers the FR-3 `not_found` shape until the owner implements
/// the endpoint (route paths are reserved here from day one). It still runs
/// the FR-4 `PageParams` extractor first, so pagination validation is live
/// on the paginated mounts from this commit (invalid params → 400 even
/// while the body is a stub).
pub async fn not_ready(_page: PageParams) -> ApiError {
    ApiError::NotFound
}

/// Router declares the deputado-endpoint mount (`/api/v1`-relative paths).
/// Detail (§5.4) has no pagination; list endpoints do.
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/deputados", any(not_ready))
        .route("/deputados/{id}", any(detail_not_ready))
        .route("/deputados/{id}/votos", any(not_ready))
}

/// Detail stub: same 404 shape, no pagination (§5.4 — t3 adds `Path` here).
pub async fn detail_not_ready() -> ApiError {
    ApiError::NotFound
}
