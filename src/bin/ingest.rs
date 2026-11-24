//! `ingest` — the ingestion CLI (AD-4: a separate runnable, never the serving
//! binary). Composition root only: args, connect, bounded migration retry,
//! run, report. A failure exits non-zero and loud (allowed for a CLI, A1).

use ptrack_backend::db;
use ptrack_backend::ingestion::IngestError;
use ptrack_backend::ingestion::dataset_current::{Options, run_from_env};
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let options = match Options::from_args(&args) { Ok(o) => o, Err(e) => return fail(e) };
    let state = match db::create_pool().await { Ok(s) => s, Err(e) => return fail(IngestError::Db(e)) };
    // Bounded migration retry: the CLI fails loudly, the server never does (A1).
    for attempt in 1..=3u64 {
        match db::run_migrations(&state.pool).await {
            Ok(()) => break,
            Err(e) if attempt == 3 => return fail(IngestError::Db(e)),
            Err(_) => tokio::time::sleep(std::time::Duration::from_secs(2 * attempt)).await,
        }
    }
    let reports = match run_from_env(&state.pool, &options).await { Ok(r) => r, Err(e) => return fail(e) };
    for report in &reports {
        println!("{}: {} rows from {} file(s)", report.dataset, report.rows, report.files);
        let lines = report.warnings.iter().chain(report.skips.iter()).chain(report.resolved.iter());
        for line in lines { eprintln!("  {line}"); }
    }
    if options.dry_run { println!("dry run: nothing written"); }
    ExitCode::SUCCESS
}

/// One loud, non-zero, single-line failure for the operator and the log.
fn fail(error: IngestError) -> ExitCode {
    eprintln!("ingest failed: {error}");
    ExitCode::FAILURE
}
