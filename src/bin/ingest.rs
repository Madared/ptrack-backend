//! `ingest` — the ingestion CLI (AD-4: a separate runnable, never the serving
//! binary). Composition root only: parse args, connect, run, report (STYLE:
//! ≤ ~40 lines, no business logic). A failure exits non-zero and loud.

use std::process::ExitCode;

use ptrack_backend::db;
use ptrack_backend::ingestion::IngestError;
use ptrack_backend::ingestion::dataset_current::{self, Options};

#[tokio::main]
async fn main() -> ExitCode {
    let options = match Options::from_args(&std::env::args().skip(1).collect::<Vec<_>>()) {
        Ok(options) => options,
        Err(e) => return fail(e),
    };
    let state = match db::create_pool().await {
        Ok(state) => state,
        Err(e) => return fail(IngestError::Db(e)),
    };
    // Bounded, synchronous migration retry: the CLI must fail loudly, the
    // server never does (tech-lead A1).
    for attempt in 1..=3 {
        match db::run_migrations(&state.pool).await {
            Ok(()) => break,
            Err(e) if attempt == 3 => return fail(IngestError::Db(e)),
            Err(_) => tokio::time::sleep(std::time::Duration::from_secs(2 * attempt)).await,
        }
    }
    match dataset_current::run_from_env(&state.pool, &options).await {
        Ok(reports) => {
            for report in &reports {
                println!("{}: {} rows from {} file(s)", report.dataset, report.rows, report.files);
                for warning in &report.warnings {
                    eprintln!("  warn: {warning}");
                }
            }
            if options.dry_run {
                println!("dry run: nothing written");
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

/// One loud, non-zero, single-line failure for the operator and the log.
fn fail(error: IngestError) -> ExitCode {
    eprintln!("ingest failed: {error}");
    ExitCode::FAILURE
}
