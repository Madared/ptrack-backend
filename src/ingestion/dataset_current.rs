//! Current-legislature orchestration (FR-31 phase 1, FR-14, NFR-9): gate →
//! discover → fetch (through the raw cache) → parse → ONE transaction per
//! dataset, freshness (incl. A4 `row_count_detail`) included. Owned by t5;
//! t6 reuses this pipeline shape via `LegislatureSelector::Number`.
//!
//! A4 dataset order is explicit: reference, then deputies, then initiatives
//! — the identity index is built when the initiatives dataset runs, AFTER
//! the deputies replace committed, so one run resolves its own names; an
//! initiatives-only run against an empty deputies set degrades to logged
//! `unknown_deputy` skips instead of failing.

use sqlx::PgPool;

use crate::db;
use crate::db::ingest::DatasetRows;
use crate::ingestion::cache::Cache;
pub use crate::ingestion::config::Options;
use crate::ingestion::config::Config;
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::discovery::{self, Located};
use crate::ingestion::parse::{self, Payload, Target};
use crate::ingestion::{Dataset, IngestError, LegislatureSelector};


/// What one dataset replace produced (the CLI prints this).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Served dataset name (`iniciativas`).
    pub dataset: &'static str,
    /// Primary-entity rows the replace published.
    pub rows: i32,
    /// Portal files read for it.
    pub files: usize,
    /// Deduplicated parse warnings.
    pub warnings: Vec<String>,
    /// A4 skip telemetry, one line per non-zero reason code (AC11).
    pub skips: Vec<String>,
    /// A4.1 resolution breakdown line (`resolved_by`), printed beside the
    /// skip lines so the resolution rate of printed names is visible.
    pub resolved: Vec<String>,
}

/// A parsed, not yet written dataset replace: the unit `dataset_current`
/// commits per dataset (FR-14). Public so the gated live suite can drive
/// the real write path from fixture rows instead of re-implementing it.
#[derive(Debug, Clone)]
pub struct Prepared {
    /// Dataset this replace publishes.
    pub dataset: Dataset,
    /// Rows the parsers produced.
    pub rows: DatasetRows,
    /// Legislature + portal page the rows are keyed to.
    pub target: Target,
    /// Deduplicated parse warnings.
    pub warnings: Vec<String>,
    /// Export URL the payload came from (freshness + audit, FR-8).
    pub export_url: String,
    /// Files read for this dataset.
    pub files: usize,
}

impl Prepared {
    /// FR-14 wipe guard: zero parsed rows never replace live rows.
    pub async fn guard_wipe(&self, pool: &PgPool) -> Result<(), IngestError> {
        if !self.rows.is_empty() {
            return Ok(());
        }
        let live = db::write::dataset_row_count(pool, self.dataset.as_str(), &self.target.legislature_id).await?;
        if live > 0 {
            return Err(IngestError::ZeroRows(format!(
                "{} parsed zero rows while {} live rows exist",
                self.dataset.as_str(),
                live
            )));
        }
        Ok(())
    }

    /// One dataset replace: closure, data rows and freshness (with the A4
    /// granularity object) in a single transaction — committed, or rolled
    /// back whole for `--dry-run`.
    pub async fn replace(&self, pool: &PgPool, dry_run: bool) -> Result<Report, IngestError> {
        let mut tx = db::write::begin(pool).await?;
        self.rows.write(&mut tx).await?;
        db::upsert_freshness(
            &mut *tx,
            self.dataset.as_str(),
            &self.target.legislature_id,
            &self.export_url,
            self.rows.row_count(),
            &crate::db::ingest::row_count_detail(&self.rows),
        )
        .await?;
        let result = if dry_run {
            tx.rollback().await.map_err(|e| IngestError::Db(e.into()))
        } else {
            tx.commit().await.map_err(|e| IngestError::Db(e.into()))
        };
        result?;
        Ok(Report {
            dataset: self.dataset.as_str(),
            rows: self.rows.row_count(),
            files: self.files,
            warnings: self.warnings.clone(),
            skips: crate::db::ingest::skip_summary_lines(&self.rows),
            resolved: crate::db::ingest::resolution_summary_lines(&self.rows),
        })
    }
}

/// Run every requested dataset: gated, discovered, fetched, parsed and
/// replaced in FK order (legislatures → parties → deputies → initiatives).
pub async fn run(pool: &PgPool, cache: &mut Cache, options: &Options) -> Result<Vec<Report>, IngestError> {
    let mut reports = Vec::new();
    for dataset in &options.datasets {
        cache.check_interval(dataset.as_str(), options.force).await?;
        let mut notes = Vec::new();
        let index = load_index(pool, *dataset, &mut notes).await;
        let mut prepared = prepare(cache, *dataset, options.legislature, &index).await?;
        prepared.warnings.extend(notes);
        prepared.guard_wipe(pool).await?;
        reports.push(prepared.replace(pool, options.dry_run).await?);
    }
    if !options.dry_run && !reports.is_empty() {
        cache.prune().await?;
    }
    Ok(reports)
}

/// A4: the identity index is ONE query, built when the initiatives dataset
/// runs — after the deputies replace committed, so this run resolves its own
/// names. A read failure is not fatal but is LOUD: it degrades every
/// diverger to a logged `unknown_deputy` skip (A4 §3), and the cause is
/// reported, never swallowed (measured twice on the live run).
async fn load_index(pool: &PgPool, dataset: Dataset, notes: &mut Vec<String>) -> DeputyIndex {
    if dataset != Dataset::Initiatives {
        return DeputyIndex::default();
    }
    match db::freshness::deputy_index_rows(pool).await {
        Ok(rows) if rows.is_empty() => {
            notes.push(
                "deputy identity index empty: no deputies ingested for this run, \
                 every printed name is skipped as unknown_deputy (A4.1 graceful degradation)"
                    .to_string(),
            );
            DeputyIndex::default()
        }
        Ok(rows) => DeputyIndex::build(rows),
        Err(e) => {
            notes.push(format!("deputy identity index query failed, divergers skipped: {e}"));
            DeputyIndex::default()
        }
    }
}

/// The `ingest` entry point: reads the environment, builds the fetcher and
/// runs, so `src/bin/ingest.rs` stays free of logic.
pub async fn run_from_env(pool: &PgPool, options: &Options) -> Result<Vec<Report>, IngestError> {
    let mut cache = Cache::new(Config::from_env()?, pool)?;
    run(pool, &mut cache, options).await
}

/// Discover, fetch and parse one dataset. Nothing is written here: a
/// failure at any stage leaves the last served snapshot untouched (FR-14).
async fn prepare(
    cache: &mut Cache,
    dataset: Dataset,
    wanted: LegislatureSelector,
    index: &DeputyIndex,
) -> Result<Prepared, IngestError> {
    let mut payloads = Vec::new();
    let mut first: Option<Located> = None;
    for source in dataset.sources() {
        let located = discovery::locate(cache, *source, wanted).await?;
        let scope = located.folder.label.clone();
        let body = cache.payload(&located.export_url, *source, Some(&scope)).await?;
        first.get_or_insert(located);
        payloads.push(Payload { source: *source, url: body.url, media: body.media, text: body.text });
    }
    let located = first.ok_or_else(|| IngestError::Discovery("dataset declares no source file".into()))?;
    let target = Target {
        legislature_id: located.folder.label.trim().to_uppercase(),
        page_url: located.page_url,
    };
    let (rows, warnings) = parse::parse(dataset, &payloads, &target, index)?;
    Ok(Prepared { dataset, rows, target, warnings, export_url: located.export_url, files: payloads.len() })
}
