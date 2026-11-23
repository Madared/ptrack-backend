//! `api::reference` — `GET /legislaturas` (§5.1) and `GET /partidos` (§5.2).
//! Stub mount created by t2 (spec AC: t3/t4 never edit `api/mod.rs`): t3
//! replaces the stub bodies below with real handlers + DTOs in this file.
//! Owner note: remove this header's stub wording when t3 lands.

use axum::Router;
use axum::routing::any;

use crate::api::error::ApiError;
use crate::state::AppState;

/// Not_ready answers the FR-3 `not_found` shape until the owner implements
/// the endpoint (route paths are reserved here from day one).
pub async fn not_ready() -> ApiError {
    ApiError::NotFound
}

/// Router declares the reference-endpoint mount (`/api/v1`-relative paths).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/legislaturas", any(not_ready))
        .route("/partidos", any(not_ready))
}
