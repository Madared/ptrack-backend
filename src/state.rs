//! Shared application state for both transports (API server, ingest CLI).
//! Owned by t2 (A1 boot resilience, tech-lead decision 8).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use sqlx::PgPool;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

/// The unreachable hermetic-test endpoint: port 1 is never served, so every
/// connection attempt fails deterministically without a live Postgres (NFR-13).
pub const TEST_DSN: &str = "postgres://127.0.0.1:1/ptrack_test_unreachable";

/// AppState is the single state handle shared by handlers and the boot task.
#[derive(Clone)]
pub struct AppState {
    /// Lazily-connecting Postgres pool (never blocks boot, A1).
    pub pool: PgPool,
    /// Schema-readiness flag written by `db::migration_task` (A1).
    pub schema: SchemaState,
}

/// SchemaState is the crate's one permitted shared-mutable-state island
/// (`.pi/STYLE.md`): an `Arc<AtomicBool>` boot-readiness flag set once by
/// `db::migration_task` after migrations apply, read by `api::gate`.
#[derive(Clone)]
pub struct SchemaState(Arc<AtomicBool>);

impl SchemaState {
    /// SchemaState::new starts not-ready (no schema proven yet).
    pub fn new() -> Self {
        Self(Arc::new(AtomicBool::new(false)))
    }

    /// ready reports whether embedded migrations have been applied.
    pub fn ready(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// set_ready flips the flag; only `db::migration_task` may call it.
    pub fn set_ready(&self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Default for SchemaState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    /// test_state is the hermetic HTTP-test state: lazy pool hardcoded to
    /// `TEST_DSN`, schema not ready. Infallible (`connect_lazy_with` takes
    /// structured options, so there is no DSN parse step to guard): the
    /// `#[cfg(test)]` boot carve-out in `.pi/STYLE.md` stays as narrow as
    /// written — no panic path on any DB or migration call.
    pub fn test_state() -> Self {
        let opts = PgConnectOptions::new()
            .host("127.0.0.1")
            .port(1)
            .database("ptrack_test_unreachable");
        let pool = PgPoolOptions::new()
            .max_connections(1)
            .acquire_timeout(Duration::from_secs(1))
            .connect_lazy_with(opts);
        Self {
            pool,
            schema: SchemaState::new(),
        }
    }

    /// test_state_ready is `test_state` with the schema flag set: exercises
    /// serving paths against an unreachable database (A1 probe/503 mapping).
    pub fn test_state_ready() -> Self {
        let state = Self::test_state();
        state.schema.set_ready();
        state
    }
}
