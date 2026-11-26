//! `db` bounded context: the only module allowed to speak SQL (`.pi/STYLE.md`).
//! Owned by t1-schema-domain; `pool.rs` is polished by t9, and t5 extends
//! `write`/`raw_cache`/`freshness` for transactional ingestion runs.

pub mod freshness;
pub mod ingest;
pub mod pool;
pub mod quality; // t8: data_quality_check log + crosscheck candidate reads (tech-lead t8 ruling, option a)
pub mod raw_cache;
pub mod read;
pub mod write;

pub use freshness::{data_as_of, dataset_freshness, upsert_freshness, DatasetFreshness};
pub use pool::{create_pool, migration_task, probe, run_migrations};
pub use raw_cache::{latest_raw_for, store_raw_fetch, RawFetch};
pub use write::{begin, dataset_row_count};

/// Thin wrapper over the two database error sources (STYLE: hand-written,
/// `thiserror`-free; consumers map this to their own error types).
#[derive(Debug)]
pub enum DbError {
    /// Query/connection failure from sqlx.
    Sqlx(sqlx::Error),
    /// Migration runner failure.
    Migration(sqlx::migrate::MigrateError),
    /// A dataset label with no writer: a caller bug, never a silent no-op
    /// (the wipe guard and every replace would otherwise count some other
    /// table).
    UnknownDataset(String),
}

impl From<sqlx::Error> for DbError {
    fn from(e: sqlx::Error) -> Self {
        DbError::Sqlx(e)
    }
}

impl From<sqlx::migrate::MigrateError> for DbError {
    fn from(e: sqlx::migrate::MigrateError) -> Self {
        DbError::Migration(e)
    }
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DbError::Sqlx(e) => write!(f, "database error: {e}"),
            DbError::Migration(e) => write!(f, "migration error: {e}"),
            DbError::UnknownDataset(name) => write!(f, "unknown dataset: {name}"),
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            DbError::Sqlx(e) => Some(e),
            DbError::Migration(e) => Some(e),
            DbError::UnknownDataset(_) => None,
        }
    }
}
