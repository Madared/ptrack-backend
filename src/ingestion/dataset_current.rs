//! Current-legislature orchestration (FR-31 phase 1, FR-14, NFR-9): gate →
//! discover → fetch (through the raw cache) → parse → ONE transaction per
//! dataset, freshness included. Owned by t5; t6 reuses this pipeline shape by
//! passing `LegislatureSelector::Number`.

use sqlx::PgPool;

use crate::db;
use crate::db::ingest::DatasetRows;
use crate::ingestion::cache::Cache;
use crate::ingestion::config::Config;
use crate::ingestion::discovery::{self, Located};
use crate::ingestion::fetch::Body;
use crate::ingestion::parse::{self, Payload, Target};
use crate::ingestion::{ALL_DATASETS, Dataset, IngestError, LegislatureSelector, Source};

/// One CLI run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// Datasets to replace (`all` expands to every dataset, in FK order).
    pub datasets: Vec<Dataset>,
    /// Which legislature to ingest.
    pub legislature: LegislatureSelector,
    /// Fetch and parse, write nothing (QA: counts must not change).
    pub dry_run: bool,
    /// Ignore the NFR-9 minimum interval.
    pub force: bool,
}

impl Options {
    /// Parse CLI arguments. `--dataset` takes one dataset name or `all` (the
    /// default); `--legislatura` takes `current` (default), a number or a
    /// roman sigla — t6 backfill uses the number form and is never default.
    pub fn from_args(args: &[String]) -> Result<Options, IngestError> {
        Ok(Options {
            datasets: match flag(args, "--dataset").as_deref() {
                None | Some("all") => ALL_DATASETS.to_vec(),
                Some(name) => vec![dataset(name)?],
            },
            legislature: match flag(args, "--legislatura").as_deref() {
                None | Some("current") => LegislatureSelector::Current,
                Some(value) => LegislatureSelector::number(value).ok_or_else(|| {
                    IngestError::Config(format!("unknown --legislatura {value} (expected current or a number)"))
                })?,
            },
            dry_run: args.iter().any(|a| a == "--dry-run"),
            force: args.iter().any(|a| a == "--force"),
        })
    }
}

/// One CLI flag value, when present.
fn flag(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

/// `--dataset` name validation, with the accepted list in the error.
fn dataset(name: &str) -> Result<Dataset, IngestError> {
    let accepted = ALL_DATASETS.iter().map(Dataset::as_str).collect::<Vec<_>>();
    Dataset::from_arg(name).ok_or_else(|| IngestError::Config(format!("unknown --dataset {name} (expected all or one of {accepted:?})")))
}

/// What one dataset replace produced (the CLI prints this).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Served dataset name (`iniciativas`).
    pub dataset: &'static str,
    /// Rows the replace published.
    pub rows: i32,
    /// Portal files read for it.
    pub files: usize,
    /// Deduplicated parse warnings.
    pub warnings: Vec<String>,
}

/// A parsed, not yet written dataset replace: the unit `dataset_current`
/// commits per dataset (FR-14). Public so the gated live suite can drive the
/// real write path from fixture rows instead of re-implementing it.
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
        let live = db::write::dataset_row_count(pool, self.dataset.as_str(), &self.target.legislatura_id).await?;
        if live > 0 {
            return Err(IngestError::ZeroRows(format!(
                "{} parsed zero rows while {} live rows exist",
                self.dataset.as_str(),
                live
            )));
        }
        Ok(())
    }

    /// One dataset replace: closure, data rows and freshness in a single
    /// transaction — committed, or rolled back whole for `--dry-run`.
    pub async fn replace(&self, pool: &PgPool, dry_run: bool) -> Result<Report, IngestError> {
        let mut tx = db::write::begin(pool).await?;
        self.rows.write(&mut tx).await?;
        db::upsert_freshness(
            &mut *tx,
            self.dataset.as_str(),
            &self.target.legislatura_id,
            &self.export_url,
            self.rows.row_count(),
        )
        .await?;
        finish(tx, dry_run).await?;
        Ok(Report {
            dataset: self.dataset.as_str(),
            rows: self.rows.row_count(),
            files: self.files,
            warnings: self.warnings.clone(),
        })
    }
}

/// Commit, or roll the whole thing back so nothing is published.
async fn finish(tx: db::write::Tx<'_>, dry_run: bool) -> Result<(), IngestError> {
    if dry_run {
        tx.rollback().await.map_err(|e| IngestError::Db(e.into()))?;
    } else {
        tx.commit().await.map_err(|e| IngestError::Db(e.into()))?;
    }
    Ok(())
}

/// Run every requested dataset against the requested legislature: each is
/// gated, discovered, fetched, parsed and replaced in order (FK order).
pub async fn run(pool: &PgPool, cache: &mut Cache, options: &Options) -> Result<Vec<Report>, IngestError> {
    let mut reports = Vec::new();
    for dataset in &options.datasets {
        cache.check_interval(dataset.as_str(), options.force).await?;
        let prepared = prepare(cache, *dataset, options.legislature).await?;
        prepared.guard_wipe(pool).await?;
        reports.push(prepared.replace(pool, options.dry_run).await?);
    }
    if !options.dry_run && !reports.is_empty() {
        cache.prune().await?;
    }
    Ok(reports)
}

/// The `ingest` entry point: reads the environment, builds the fetcher and
/// runs, so `src/bin/ingest.rs` stays free of logic.
pub async fn run_from_env(pool: &PgPool, options: &Options) -> Result<Vec<Report>, IngestError> {
    let mut cache = Cache::new(Config::from_env()?, pool)?;
    run(pool, &mut cache, options).await
}

/// Discover, fetch and parse one dataset. Nothing is written here: a failure
/// at any stage leaves the last served snapshot untouched (FR-14).
async fn prepare(
    cache: &mut Cache,
    dataset: Dataset,
    wanted: LegislatureSelector,
) -> Result<Prepared, IngestError> {
    let mut payloads = Vec::new();
    let mut first: Option<Located> = None;
    for source in dataset.sources() {
        let located = discovery::locate(cache, *source, wanted).await?;
        let scope = located.folder.sigla.clone();
        let body = cache.payload(&located.export_url, *source, Some(&scope)).await?;
        first.get_or_insert(located);
        payloads.push(payload_of(*source, body));
    }
    let located = first.ok_or_else(|| IngestError::Discovery("dataset declares no source file".into()))?;
    let target = Target {
        legislatura_id: located.folder.sigla.trim().to_uppercase(),
        page_url: located.page_url,
    };
    let (rows, warnings) = parse::parse(dataset, &payloads, &target)?;
    Ok(Prepared { dataset, rows, target, warnings, export_url: located.export_url, files: payloads.len() })
}

/// One fetched body as the parse contract expects it.
fn payload_of(source: Source, body: Body) -> Payload {
    Payload { source, url: body.url, media: body.media, text: body.text }
}
