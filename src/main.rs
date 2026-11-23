//! SERVE transport composition root (A1, tech-lead decision 8).
//! Boot never blocks on the database: pool (lazy) → spawn migration task →
//! bind → serve. The only fatal failure is an unparseable `DATABASE_URL`.

#[tokio::main]
async fn main() {
    let state = match ptrack_backend::db::create_pool().await {
        Ok(state) => state,
        // Config error (unparseable DSN): one line, exit 1, nothing bound (A1 §1).
        Err(err) => {
            eprintln!("invalid DATABASE_URL: {err}");
            std::process::exit(1);
        }
    };
    // Migrations run in the background with bounded backoff; an unreachable
    // Postgres keeps the server alive serving 503s (FR-14, NFR-10).
    tokio::spawn(ptrack_backend::db::migration_task(state.clone()));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080")
        .await
        .expect("port 8080 in use");
    println!("ptrack-backend listening on http://0.0.0.0:8080 (/api/v1 gated until schema ready)");
    axum::serve(listener, ptrack_backend::api::root_router(state))
        .await
        .expect("server error");
}
