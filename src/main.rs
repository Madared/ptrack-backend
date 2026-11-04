#[tokio::main]
async fn main() {
    let state = ptrack_backend::db::create_pool().await.expect("failed to create pool");
    let app = ptrack_backend::router::build_router(state);
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .expect("port 8080 in use");
    println!("ptrack-backend scaffold");
    println!("listening on http://0.0.0.0:8080");
    axum::serve(listener, app).await.expect("server error");
}
