use crate::state::AppState;

/// Build the application state with a lazily-connecting pool.
///
/// Uses `connect_lazy`, so no Postgres server is required for the pool to be
/// created (build/test/run work without a live database).
pub async fn create_pool() -> Result<AppState, sqlx::Error> {
    let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "postgres://localhost/ptrack".into());
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        // Bound acquisition so /readyz fails fast when no DB is up.
        .acquire_timeout(std::time::Duration::from_secs(3))
        .connect_lazy(&url)?;
    Ok(AppState { pool })
}
