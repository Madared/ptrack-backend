//! Historical backfill (FR-31 phase 2, FR-14, AD-12): ONE legislature per
//! run, oldest→newest from II to current-1, each dataset committed in its own
//! transaction by the same `dataset_current::Prepared` t5 uses — a failing
//! legislature leaves the API serving unchanged data. The carrier is the
//! legislature's own XML export, found through `export::locate` (FR-7, NFR-9).
//! Freshness needs no code: `Prepared::replace` upserts per
//! `(dataset, legislature)`, so `data_as_of` advances with each completed
//! legislature, no `api/` change. Tests: `dataset_backfill/tests` + gated DB suite.

use sqlx::PgPool;

use crate::db;
use crate::ingestion::Dataset;
use crate::ingestion::IngestError;
use crate::ingestion::LegislatureSelector;
use crate::ingestion::cache::Cache;
use crate::ingestion::config::Config;
use crate::ingestion::dataset_current::{Options, Prepared, Report};
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::discovery::{Folder, Located};
use crate::ingestion::dataset_backfill::export::{locate, portal_legislatures};
use crate::ingestion::parse::{self, Payload, Target};

pub(crate) mod export;

/// The range start: II. The Constituinte publishes no export of the measured
/// shape and I splits into `IniciativasIA/IB.xml` (FR-31 phase 2).
pub const FIRST_BACKFILL_LEGISLATURE: i32 = 2;

/// True when `--backfill-next` was asked for; read here so t5's argument
/// surface (`config::Options`) stays untouched.
pub fn next_requested(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "--backfill-next")
}

/// True when the arguments ask for the HISTORICAL path: an explicit
/// `--legislatura <number>` or `--backfill-next`. An omitted flag never
/// changes t5's current-legislature run (FR-31): the backfill is never the
/// default, and `--backfill-next` routes on the flag alone because its
/// legislature comes from the database, not from the selector.
pub fn historical_requested(args: &[String], options: &Options) -> bool {
    next_requested(args) || matches!(options.legislature, LegislatureSelector::Number(_))
}

/// Backfill exactly one legislature: datasets in FK order, one transaction
/// each; an export that publishes nothing is refused (AC7, FR-14).
pub async fn run(
    pool: &PgPool,
    cache: &mut Cache,
    options: &Options,
    legislature: i32,
) -> Result<Vec<Report>, IngestError> {
    if legislature < FIRST_BACKFILL_LEGISLATURE {
        return Err(IngestError::Config(format!(
            "legislature {legislature} is outside the backfill range (II onward is {})",
            FIRST_BACKFILL_LEGISLATURE
        )));
    }
    let mut reports = Vec::new();
    for dataset in &options.datasets {
        cache.check_interval(dataset.as_str(), options.force).await?;
        let mut notes = Vec::new();
        let index = load_index(pool, *dataset, &mut notes).await;
        let mut prepared = prepare(cache, *dataset, LegislatureSelector::Number(legislature), &index).await?;
        prepared.warnings.extend(notes);
        refuse_empty(&prepared, legislature)?;
        prepared.guard_wipe(pool).await?;
        let report = prepared.replace(pool, options.dry_run).await?;
        reports.push(report);
    }
    if !options.dry_run && !reports.is_empty() {
        cache.prune().await?;
    }
    Ok(reports)
}

/// The oldest legislature of the range that is not ingested yet, then the
/// whole pass for it: an interrupted backfill resumes where it stopped,
/// because a completed legislature already has published rows (NFR-9).
pub async fn run_next(pool: &PgPool, cache: &mut Cache, options: &Options) -> Result<Vec<Report>, IngestError> {
    let legislature = oldest_pending(pool, cache).await?;
    run(pool, cache, options, legislature).await
}

/// The oldest range legislature with no published `iniciativas` rows.
pub async fn oldest_pending(pool: &PgPool, cache: &mut Cache) -> Result<i32, IngestError> {
    let folders = backfill_range(&portal_legislatures(cache).await?);
    for folder in folders {
        let live = db::dataset_row_count(pool, Dataset::Initiatives.as_str(), &folder.label).await?;
        if live == 0 {
            return Ok(folder.number);
        }
    }
    Err(IngestError::Config(
        "every legislature from II up to the current one is already ingested".to_string(),
    ))
}

/// The backfill range, oldest first: legislature II up to the one before
/// the current legislature, which is t5's job (FR-31). The Constituinte and
/// I are outside it — the first publishes no export of this shape and the
/// second splits into `IniciativasIA/IB.xml`.
fn backfill_range(folders: &[Folder]) -> Vec<Folder> {
    let current = folders.iter().map(|folder| folder.number).max().unwrap_or_default();
    let mut range: Vec<Folder> = folders
        .iter()
        .filter(|folder| folder.number >= FIRST_BACKFILL_LEGISLATURE && folder.number < current)
        .cloned()
        .collect();
    range.sort_by_key(|folder| folder.number);
    range
}

/// Discover, fetch and parse one dataset: nothing is written here, so any
/// failure leaves the last served snapshot untouched (FR-14).
async fn prepare(
    cache: &mut Cache,
    dataset: Dataset,
    wanted: LegislatureSelector,
    index: &DeputyIndex,
) -> Result<Prepared, IngestError> {
    let mut payloads = Vec::new();
    let mut first: Option<Located> = None;
    for source in dataset.sources() {
        let located = locate(cache, *source, wanted).await?;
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

/// AC7: a legislature that publishes nothing is refused, empty database or
/// not — t5's wipe guard alone would let a first empty backfill pass.
fn refuse_empty(prepared: &Prepared, legislature: i32) -> Result<(), IngestError> {
    if prepared.rows.is_empty() {
        return Err(IngestError::ZeroRows(format!(
            "legislature {legislature}: {} parsed zero rows from the portal export",
            prepared.dataset.as_str()
        )));
    }
    Ok(())
}

/// A4/A4.1: the identity index is ONE query, loaded when the initiatives
/// dataset runs — after this run's deputies replace, so a historical
/// legislature resolves its own printed names. A read failure is loud, not
/// fatal: divergers degrade to `unknown_deputy`, never a guess.
async fn load_index(pool: &PgPool, dataset: Dataset, notes: &mut Vec<String>) -> DeputyIndex {
    if dataset != Dataset::Initiatives {
        return DeputyIndex::default();
    }
    match db::freshness::deputy_index_rows(pool).await {
        Ok(rows) if rows.is_empty() => {
            notes.push(
                "deputy identity index empty: no deputies ingested, every printed name is skipped as unknown_deputy (A4.1)"
                    .to_string(),
            );
            DeputyIndex::default()
        }
        Ok(rows) => DeputyIndex::build(rows),
        Err(error) => {
            notes.push(format!("deputy identity index query failed, divergers skipped: {error}"));
            DeputyIndex::default()
        }
    }
}

/// The legislature number an explicit backfill run was asked for. `Current`
/// is never a backfill target: t5 owns the current legislature (FR-31), so
/// an omitted `--legislatura` refuses here instead of fetching twice.
pub fn legislature_of(options: &Options) -> Result<i32, IngestError> {
    match options.legislature {
        LegislatureSelector::Number(number) => Ok(number),
        LegislatureSelector::Current => Err(IngestError::Config(
            "the backfill path needs --legislatura <number> or --backfill-next".to_string(),
        )),
    }
}

/// The `ingest` entry point: env, fetcher, one run.
pub async fn run_from_env(pool: &PgPool, options: &Options, next: bool) -> Result<Vec<Report>, IngestError> {
    let mut cache = Cache::new(Config::from_env()?, pool)?;
    if next {
        return run_next(pool, &mut cache, options).await;
    }
    let legislature = legislature_of(options)?;
    run(pool, &mut cache, options, legislature).await
}

#[cfg(test)]
mod tests;
