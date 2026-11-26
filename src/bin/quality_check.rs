//! `quality_check` — the FR-28 verification CLI (AD-4: a runnable, never an
//! endpoint). Composition root only: arguments, connect, bounded migration
//! retry, run, report, exit code. A failure exits non-zero and loud; a CLI may
//! not panic (A1).
//!
//! Exit codes: `0` every legislature passed or is not covered by the
//! independent source, `1` any verdict against our data, `2` a tool or IO
//! failure. `--help` prints the same contract.

use std::process::ExitCode;
use std::time::Duration;

use ptrack_backend::crosscheck::{self, CheckReport};
use ptrack_backend::db;

/// Usage text, including the exit-code contract (AC5).
const HELP: &str = "\
quality_check — FR-28 vote cross-check against an independent source (openAR)

USAGE:
  quality_check --all [--force] [--json]
  quality_check --legislatura <number|roman label> [--force] [--json]

FLAGS:
  --all                 check every legislature the API serves (one verdict each)
  --legislatura <n>     check one legislature, by number (17) or label (XVII)
  --force               ignore the 24 h result cache and ask the source again
  --json                emit the report as one JSON document (CI attachment)
  --help, -h            this text

EXIT CODES:
  0  every legislature passed, or is not covered by the independent source
  1  any mismatch or no_data verdict — investigate our record (FR-28)
  2  tool or IO failure: arguments, database, or the source could not be read

The AR remains the normative source of record: this tool never corrects data.
It appends one `data_quality_check` row per legislature with both source URLs.
";

#[tokio::main]
async fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let json = args.iter().any(|arg| arg == "--json");
    let outcome = quality_check(&args).await;
    emit(&outcome.reports, outcome.failure.as_ref(), json);
    ExitCode::from(crosscheck::exit_code(&outcome.reports, outcome.failure.as_ref()))
}

/// What one run produced: the verdicts it managed to measure, plus the tool
/// failure that stopped it (if any).
struct Outcome {
    reports: Vec<CheckReport>,
    failure: Option<crosscheck::CheckError>,
}

/// Arguments → pool → migrations → checks. Every failure is a value, never a
/// panic, so the caller still prints what was measured before it broke.
async fn quality_check(args: &[String]) -> Outcome {
    let options = match crosscheck::Options::from_args(args) {
        Ok(options) => options,
        Err(error) => return Outcome { reports: Vec::new(), failure: Some(error) },
    };
    let state = match db::create_pool().await {
        Ok(state) => state,
        Err(error) => return Outcome { reports: Vec::new(), failure: Some(error.into()) },
    };
    if let Err(error) = migrate(&state.pool).await {
        return Outcome { reports: Vec::new(), failure: Some(error.into()) };
    }
    match crosscheck::run(&state.pool, &options).await {
        Ok(reports) => Outcome { reports, failure: None },
        Err(error) => Outcome { reports: Vec::new(), failure: Some(error) },
    }
}

/// Bounded migration retry, as in `ingest`: the tool needs its own log table,
/// and a database that never answers is an exit-2 failure (A1).
async fn migrate(pool: &sqlx::PgPool) -> Result<(), db::DbError> {
    for attempt in 1..=3u64 {
        match db::run_migrations(pool).await {
            Ok(()) => return Ok(()),
            Err(error) if attempt == 3 => return Err(error),
            Err(_) => tokio::time::sleep(Duration::from_secs(2 * attempt)).await,
        }
    }
    Ok(())
}

/// Print the verdicts (lines, or one JSON document) and any failure line.
fn emit(reports: &[CheckReport], failure: Option<&crosscheck::CheckError>, json: bool) {
    if json {
        let document = serde_json::json!({ "reports": reports, "failure": failure.map(ToString::to_string) });
        println!("{}", serde_json::to_string_pretty(&document).unwrap_or_default());
    } else {
        for report in reports {
            println!("{}", report.line());
            for line in &report.discrepancies {
                println!("  mismatch: {line}");
            }
            for note in &report.notes {
                println!("  note: {note}");
            }
        }
    }
    if let Some(error) = failure {
        eprintln!("quality_check failed: {error}");
    }
}
