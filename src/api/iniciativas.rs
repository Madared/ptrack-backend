//! `api::iniciativas` — `GET /iniciativas`, `/iniciativas/{id}`,
//! `/iniciativas/{id}/votos` (§5.6–§5.8). Stub mount created by t2 so t4
//! fills this file only and never edits `api/mod.rs`.
//!
//! Path-param note (t4): see `api::deputados` — axum 0.8 rejects static vs
//! named-wildcard overlap at one level; register only templated paths.

use axum::Router;
use axum::routing::any;

use crate::api::error::ApiError;
use crate::api::pagination::PageParams;
use crate::state::AppState;

/// Not_ready answers the FR-3 `not_found` shape until the owner implements
/// the endpoint; list mounts run the FR-4 `PageParams` extractor first, so
/// pagination validation is live from this commit (see `api::deputados`).
pub async fn not_ready(_page: PageParams) -> ApiError {
    ApiError::NotFound
}

/// Detail stub: same 404 shape, no pagination (§5.7 — t4 adds `Path` here).
pub async fn detail_not_ready() -> ApiError {
    ApiError::NotFound
}

/// Router declares the iniciativa-endpoint mount (`/api/v1`-relative paths).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/iniciativas", any(not_ready))
        .route("/iniciativas/{id}", any(detail_not_ready))
        .route("/iniciativas/{id}/votos", any(not_ready))
}
