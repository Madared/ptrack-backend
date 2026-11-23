#[tokio::main]
async fn main() {
    let state = ptrack_backend::db::create_pool()
        .await
        .expect("failed to create pool");
    // Apply embedded migrations at boot (FR-10); idempotent on re-run (FR-14).
    ptrack_backend::db::run_migrations(&state.pool)
        .await
        .expect("failed to run migrations");
    let app = ptrack_backend::router::build_router(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .expect("port 8080 in use");
    println!("ptrack-backend scaffold");
    println!("listening on http://0.0.0.0:8080");
    axum::serve(listener, app).await.expect("server error");
}
