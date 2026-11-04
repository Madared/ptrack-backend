use axum::{
    Json,
    extract::State,
    http::StatusCode,
    routing::get,
    Router,
};

use crate::state::AppState;

async fn hello() -> Json<serde_json::Value> {
    Json(serde_json::json!({"message": "hello"}))
}

async fn readyz(State(state): State<AppState>) -> StatusCode {
    match sqlx::query("SELECT 1").execute(&state.pool).await {
        Ok(_) => StatusCode::OK,
        // No live database available => report not-ready gracefully.
        Err(_) => StatusCode::SERVICE_UNAVAILABLE,
    }
}

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/hello", get(hello))
        .route("/readyz", get(readyz))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    use super::build_router;
    use crate::state::AppState;

    async fn test_state() -> AppState {
        // Lazy pool: no Postgres connection is attempted or required.
        crate::db::create_pool().await.unwrap()
    }

    #[tokio::test]
    async fn hello_returns_200_with_json_message() {
        let app = build_router(test_state().await);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/hello")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json, serde_json::json!({"message": "hello"}));
    }

    #[tokio::test]
    async fn readyz_returns_503_without_live_database() {
        let app = build_router(test_state().await);
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/readyz")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();

        // No live Postgres in this environment => 503 gracefully.
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
}
