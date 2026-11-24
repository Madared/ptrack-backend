//! Gate, scratch session and database drivers for the t6 backfill suite.
//! The suite shares ONE scratch database, serialized by a process-wide lock
//! (each test resets the shared tables when it opens), because the backfill
//! reads global state: `oldest_pending` counts rows, `Cache` reads
//! `raw_fetch`, freshness is keyed per dataset + legislature.

use std::sync::{Mutex, MutexGuard, PoisonError};

use sqlx::{PgPool, Row};

use ptrack_backend::db;
use ptrack_backend::ingestion::Dataset;
use ptrack_backend::ingestion::IngestError;
use ptrack_backend::ingestion::LegislatureSelector;
use ptrack_backend::ingestion::cache::Cache;
use ptrack_backend::ingestion::config::Config;
use ptrack_backend::ingestion::dataset_backfill;
use ptrack_backend::ingestion::dataset_current::{Options, Report};

/// Every table one ingestion write path touches; the reset statement below
/// cascades, so FK children are covered by their parents.
const TABLES: &[&str] = &[
    "raw_fetch",
    "ingestion_freshness",
    "legislatures",
    "parties",
    "deputies",
    "deputy_parliamentary_names",
    "mandates",
    "initiatives",
    "author",
    "initiative_events",
    "roll_calls",
    "ballots",
    "party_block_votes",
];

/// One scratch database for the whole suite; the lock makes the tests
/// sequential so their shared tables never race.
static DB_LOCK: Mutex<()> = Mutex::new(());

/// A connected, migrated, reset scratch session. Dropping it releases the
/// suite lock — the guard field is declared first so it outlives the pool.
pub struct Session {
    _guard: MutexGuard<'static, ()>,
    /// Pool of the scratch database `DATABASE_URL` points at.
    pub pool: PgPool,
}

/// Open the gated scratch session, or `None` when the gate is off (the
/// sprint's shared live-DB rule: plain `cargo test` stays green with no
/// database at all).
pub async fn open() -> Option<Session> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping t6 backfill live-DB suite (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let guard = DB_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let dsn = std::env::var("DATABASE_URL")
        .expect("PTRACK_DB_TESTING=1 needs DATABASE_URL (a scratch database, never live ptrack)");
    let pool = PgPool::connect(&dsn).await.expect("scratch connection");
    db::run_migrations(&pool).await.expect("migrations");
    sqlx::query(&format!("TRUNCATE TABLE {} CASCADE", TABLES.join(", ")))
        .execute(&pool)
        .await
        .expect("reset");
    Some(Session { _guard: guard, pool })
}

/// Backfill CLI options: one dataset (the CLI's `--dataset iniciativas`,
/// the only family the suite seeds) and `--force`, so the NFR-9 interval
/// gate — covered by t5's suite — never hides what this suite measures.
pub fn options(dry_run: bool) -> Options {
    Options {
        datasets: vec![Dataset::Initiatives],
        legislature: LegislatureSelector::Number(dataset_backfill::FIRST_BACKFILL_LEGISLATURE),
        dry_run,
        force: true,
    }
}

/// One `dataset_backfill::run` with a fresh cache — the CLI builds a new
/// fetcher per invocation, and the suite must not share memoized pages.
pub async fn backfill(pool: &PgPool, options: &Options, legislature: i32) -> Result<Vec<Report>, IngestError> {
    let mut cache = Cache::new(Config::default(), pool).expect("cache client");
    dataset_backfill::run(pool, &mut cache, options, legislature).await
}

/// One `--backfill-next` pass: pick the oldest pending legislature, run it.
pub async fn backfill_next(pool: &PgPool, options: &Options) -> Result<Vec<Report>, IngestError> {
    let mut cache = Cache::new(Config::default(), pool).expect("cache client");
    dataset_backfill::run_next(pool, &mut cache, options).await
}

/// The legislature `--backfill-next` would pick next, or the loud refusal
/// when the whole backfill range is already ingested.
pub async fn oldest_pending(pool: &PgPool) -> Result<i32, IngestError> {
    let mut cache = Cache::new(Config::default(), pool).expect("cache client");
    dataset_backfill::oldest_pending(pool, &mut cache).await
}

/// Row counts of every touched table — the "served data unchanged" evidence.
pub async fn counts(pool: &PgPool) -> Vec<(String, i64)> {
    let mut counts = Vec::with_capacity(TABLES.len());
    for table in TABLES {
        let row = sqlx::query(&format!("SELECT count(*)::bigint AS n FROM {table}"))
            .fetch_one(pool)
            .await
            .unwrap();
        counts.push(((*table).to_string(), row.get::<i64, _>("n")));
    }
    counts
}

/// One dataset's freshness row (`row_count`, `last_success_at`) for a
/// legislature, when that legislature was ingested.
pub async fn freshness(
    pool: &PgPool,
    dataset: &str,
    legislature: &str,
) -> Option<(i32, chrono::DateTime<chrono::Utc>)> {
    sqlx::query_as(
        "SELECT row_count, last_success_at FROM ingestion_freshness
         WHERE dataset = $1 AND legislature_id = $2",
    )
    .bind(dataset)
    .bind(legislature)
    .fetch_optional(pool)
    .await
    .unwrap()
}
