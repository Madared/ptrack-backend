//! Lazy connection pool + in-code migration runner (no sqlx CLI on this box).
//! Owned by t2 since A1 (handed over from t1/t9); t5 must not touch it.
//! Env-only config, no credentials (NFR-12).

use std::env;
use std::time::Duration;

use sqlx::PgPool;

use crate::db::DbError;
use crate::state::{AppState, SchemaState};

/// Fallback DSN when `DATABASE_URL` is unset (README provisioning).
const DEFAULT_DSN: &str = "postgres://localhost/ptrack";

/// Build the application state with a lazily-connecting pool.
///
/// Uses `connect_lazy`, so no Postgres server is required for the pool to be
/// created (build/test/run work without a live database). The 3 s acquire
/// timeout makes `/readyz` fail fast when the DB is down. The only error
/// case is an unparseable `DATABASE_URL` — a config error, the one fatal
/// boot failure allowed (A1). The schema flag starts not-ready.
pub async fn create_pool() -> Result<AppState, DbError> {
    let url = match env::var("DATABASE_URL") {
        Ok(ref u) if !u.is_empty() => u.clone(),
        _ => DEFAULT_DSN.to_string(),
    };
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(3))
        .connect_lazy(&url)?;
    Ok(AppState {
        pool,
        schema: SchemaState::new(),
    })
}

/// Apply the embedded migrations (`sqlx::migrate!`, FR-10).
///
/// Idempotent: re-running against an already-migrated database applies
/// nothing new. The sqlx migrator takes an advisory lock, so a server boot
/// and `src/bin/ingest.rs` may migrate concurrently (one waits; both end
/// "already applied").
pub async fn run_migrations(pool: &PgPool) -> Result<(), DbError> {
    sqlx::migrate!("./migrations").run(pool).await?;
    Ok(())
}

/// Probe checks live database reachability (`SELECT 1`) for `/readyz`
/// (FR-14, NFR-10). Bounded by the pool's 3 s acquire timeout.
pub async fn probe(pool: &PgPool) -> Result<(), DbError> {
    sqlx::query("SELECT 1").execute(pool).await?;
    Ok(())
}

/// Migration_task applies migrations in the background until the schema
/// exists, then opens the readiness flag (A1, tech-lead decision 8).
///
/// Backoff: 1 s, 4 s, 16 s, then a steady 30 s — indefinitely. Warnings are
/// rate-limited (first failure, then every 10th) so an outage logs instead
/// of spamming. No panic path: a database outage must degrade to 503s,
/// never kill the server, and recovery needs no process restart.
pub async fn migration_task(state: AppState) {
    let mut failures: u32 = 0;
    loop {
        match run_migrations(&state.pool).await {
            Ok(()) => {
                state.schema.set_ready();
                eprintln!("INFO schema ready; gate open");
                return;
            }
            Err(err) => {
                failures += 1;
                if failures == 1 || failures % 10 == 0 {
                    eprintln!("WARN migration failed (attempt {failures}), retrying: {err}");
                }
                tokio::time::sleep(retry_delay(failures)).await;
            }
        }
    }
}

/// Retry_delay is the A1 backoff schedule: 1 s, 4 s, 16 s, then 30 s steady.
fn retry_delay(failures: u32) -> Duration {
    match failures {
        1 => Duration::from_secs(1),
        2 => Duration::from_secs(4),
        3 => Duration::from_secs(16),
        _ => Duration::from_secs(30),
    }
}

#[cfg(test)]
mod tests {
    use super::retry_delay;
    use std::time::Duration;

    #[test]
    fn retry_delay_follows_the_a1_backoff_schedule() {
        assert_eq!(retry_delay(1), Duration::from_secs(1));
        assert_eq!(retry_delay(2), Duration::from_secs(4));
        assert_eq!(retry_delay(3), Duration::from_secs(16));
        assert_eq!(retry_delay(4), Duration::from_secs(30));
        assert_eq!(retry_delay(u32::MAX), Duration::from_secs(30));
    }
}
