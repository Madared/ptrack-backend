//! Lazy connection pool + in-code migration runner (no sqlx CLI on this box).
//! Env-only config, no credentials (NFR-12). `create_pool` is moved verbatim
//! from the scaffold `src/db.rs` (its return type keeps `router.rs` and its
//! tests untouched); t9 may polish pool parameters.

use crate::state::AppState;

use crate::db::DbError;

/// Build the application state with a lazily-connecting pool.
///
/// Uses `connect_lazy`, so no Postgres server is required for the pool to be
/// created (build/test/run work without a live database). The 3 s acquire
/// timeout makes `/readyz` fail fast when the DB is down.
pub async fn create_pool() -> Result<AppState, DbError> {
    let url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://localhost/ptrack".into());
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(std::time::Duration::from_secs(3))
        .connect_lazy(&url)?;
    Ok(AppState { pool })
}

/// Apply the embedded migrations (`sqlx::migrate!`, FR-10).
///
/// Idempotent: re-running against an already-migrated database applies
/// nothing new. Called at boot by `main.rs` and by `src/bin/ingest.rs` (t5).
pub async fn run_migrations(pool: &sqlx::PgPool) -> Result<(), DbError> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}
