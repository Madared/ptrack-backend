//! `crosscheck` bounded context (FR-28): for every ingested legislature, pick
//! one deterministic roll call, compare it against an independent published
//! record, print the verdict and append it to `data_quality_check`. Tooling
//! only: the API never imports this module (AD-4, NFR-10), the tool writes
//! nothing but its own log table, and a mismatch is always an *investigate*
//! request, never a correction — the AR stays the normative source of record.
//!
//! Coverage: one vote per legislature, selected deterministically by
//! [`crate::db::quality::candidates`] so re-runs measure the same vote.
//! Politeness: one sequential source client with its own timeouts, and a
//! verdict logged within `REUSE_HOURS` is replayed from the log instead of
//! dialing the third party again (NFR-9) unless `--force`.
//!
//! A2 split (200-line limit): arguments in [`options`], the published verdict
//! in [`report`]/[`outcome`], the orchestration in [`run`]; the module's public
//! surface below is exactly what `quality_check` consumed before the split.

pub mod compare;
#[cfg(test)]
mod fixture_checks;
mod options;
mod outcome;
mod report;
mod run;
pub mod sources;
mod verdict;

pub use options::{Options, Target};
pub use outcome::Outcome;
pub use report::CheckReport;
pub use run::run;

/// Independent source consulted (the log's auditable name, FR-28).
pub const SOURCE_NAME: &str = "openar.pt";

/// NFR-9 reuse window for a verdict already in the log.
pub const REUSE_HOURS: i64 = 24;

/// Statuses that mean "our record needs investigating" (exit 1).
pub const FAILING: [&str; 2] = ["mismatch", "no_data"];

/// Statuses that mean the tool could not measure (exit 2).
pub const TOOL_FAILURES: [&str; 2] = ["source_unavailable", "parse_error"];

/// Every way one run can fail as a tool (one hand-written enum per module).
#[derive(Debug)]
pub enum CheckError {
    /// Database unreachable, or the audit-log write failed.
    Db(crate::db::DbError),
    /// Arguments are missing, malformed or select nothing.
    Config(String),
    /// The independent source could not be asked at all.
    Unreachable(String),
    /// The source answered in a shape we cannot read.
    Parse(String),
}

impl From<crate::db::DbError> for CheckError {
    fn from(error: crate::db::DbError) -> Self {
        CheckError::Db(error)
    }
}

impl std::fmt::Display for CheckError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckError::Db(e) => write!(f, "database error: {e}"),
            CheckError::Config(e) => write!(f, "usage error: {e}"),
            CheckError::Unreachable(e) => write!(f, "independent source unreachable: {e}"),
            CheckError::Parse(e) => write!(f, "independent source changed shape: {e}"),
        }
    }
}

impl std::error::Error for CheckError {}

/// Process exit code, documented in `--help`: 0 every legislature passed or is
/// simply not covered by the source; 1 any verdict against our data
/// (`mismatch`, `no_data`); 2 a tool or IO failure.
#[must_use]
pub fn exit_code(reports: &[CheckReport], failure: Option<&CheckError>) -> u8 {
    if failure.is_some() || reports.iter().any(|r| TOOL_FAILURES.contains(&r.status.as_str())) {
        return 2;
    }
    if reports.iter().any(|r| FAILING.contains(&r.status.as_str())) {
        return 1;
    }
    0
}
