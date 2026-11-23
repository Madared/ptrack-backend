//! A1 readiness gate (tech-lead decision 8): 503 until the schema exists.
//! Owned by t2.

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::api::error::ApiError;
use crate::state::AppState;

/// Require_schema answers 503 `service_unavailable` (FR-3 body, no
/// `details`) for every request under the `/api/v1` nest while the schema
/// is not ready.
///
/// This deliberately runs BEFORE routing: an unknown `/api/v1/...` path
/// while migrations are still pending is a 503, not a 404, because until
/// the schema exists the API has no shape to route against — answering 404
/// or letting queries fail with "relation does not exist" (500) would be
/// both a wrong code and a lie about data health (A1 §3, FR-14, NFR-10).
/// Once the flag is set, requests fall through to the router untouched.
pub async fn require_schema(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    if state.schema.ready() {
        return next.run(request).await;
    }
    ApiError::Unavailable.into_response()
}
