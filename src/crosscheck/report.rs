//! The published verdict: `CheckReport` — what the CLI prints, what the log
//! table stores, and what `--json` hands to CI. Small text helpers for the
//! summary object live here because the report is their only consumer.

use chrono::{DateTime, Utc};
use serde::Serialize;

/// The verdict for one legislature: what is printed, and what is logged.
#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    /// Legislature this verdict covers.
    pub legislature_id: String,
    /// Roll call both sides were compared on (empty when nothing was measured).
    pub roll_call_id: String,
    /// Initiative that roll call belongs to.
    pub initiative_id: String,
    /// `pass` | `mismatch` | `not_covered` | `no_data` | `source_unavailable`
    /// | `parse_error` (the migration's CHECK vocabulary).
    pub status: String,
    /// Independent source consulted.
    pub source_name: String,
    /// The source URL the verdict was measured against (auditable).
    pub source_url: String,
    /// The AR's own URL for the same vote (FR-8).
    pub ar_source_url: String,
    /// Our side: per-value counts, the source's counts, the spot-checks.
    pub our_summary: serde_json::Value,
    /// Discrepancy lines against our record (empty on a pass).
    pub discrepancies: Vec<String>,
    /// Coverage observations — never a failure of our data.
    pub notes: Vec<String>,
    /// When the verdict was measured (replayed from, when cached).
    pub checked_at: DateTime<Utc>,
    /// True when the NFR-9 window replayed a logged verdict (zero requests).
    pub cached: bool,
}

impl CheckReport {
    /// The operator line FR-28 requires: legislature, both counts, status,
    /// source URL, checked_at.
    pub fn line(&self) -> String {
        format!(
            "{} vote={} status={} ours={} source={} cached={} url={} ar={} at={}",
            self.legislature_id,
            self.roll_call_id,
            self.status,
            counts(&self.our_summary, "blocks"),
            counts(&self.our_summary, "source_blocks"),
            self.cached,
            self.source_url,
            self.ar_source_url,
            self.checked_at.to_rfc3339(),
        )
    }

    /// The `detail` column: discrepancy lines, else the reason or note text.
    pub fn detail(&self) -> Option<String> {
        if !self.discrepancies.is_empty() {
            return Some(self.discrepancies.join("\n"));
        }
        if !self.notes.is_empty() {
            return Some(self.notes.join("\n"));
        }
        field(&self.our_summary, "reason")
    }
}

/// `{"favorable":3,"against":2}` rendering of one summary object.
pub fn counts(summary: &serde_json::Value, key: &str) -> String {
    summary.get(key).map(serde_json::Value::to_string).unwrap_or_else(|| "null".to_string())
}

/// A stored free-text field, when it holds one.
pub fn field(summary: &serde_json::Value, key: &str) -> Option<String> {
    summary.get(key).and_then(|v| v.as_str()).map(str::to_string)
}

/// Split a stored `detail` back into lines.
pub fn lines(detail: Option<String>) -> Vec<String> {
    detail.map(|d| d.lines().map(str::to_string).collect()).unwrap_or_default()
}
