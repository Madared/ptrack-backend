//! The shapes a crosscheck verdict is made of: one finding against our data
//! ([`Discrepancy`], always with the A4 §8 identity keys), one verified
//! identity ([`SpotCheck`]), the per-state [`Counts`] maps, and the aggregate
//! [`Verdict`] the orchestrator turns into a log row. Pure data — no I/O.

use serde::Serialize;

use crate::db::quality::{BallotRow, GroupBlock};

use super::sources::{Entry, SourceVote};

/// How many deputy-level identities one check spot-checks (FR-28 AC: ≥ 3).
pub const SPOT_CHECK_LIMIT: usize = 5;

/// One finding against our data, always readable without re-running the check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Discrepancy {
    /// `outcome` | `group` | `ballot`.
    pub kind: String,
    /// Group acronym, deputy name, or `outcome` for the vote itself.
    pub subject: String,
    /// What our record states (value, or verbatim label for `other`).
    pub ours: String,
    /// What the independent source states, or `not stated`.
    pub theirs: String,
    /// `roll_call` / `recorded_divergence` (A4 §8); empty at group level.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub ballot_kind: String,
    /// `full_name` / `parliamentary_name` (A4.1); empty at group level.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name_key: String,
}

impl Discrepancy {
    /// One-line rendering for the report and the log `detail` column.
    pub fn line(&self) -> String {
        let mut out = format!("{} {}: ours={} source={}", self.kind, self.subject, self.ours, self.theirs);
        if !self.ballot_kind.is_empty() {
            out.push_str(&format!(" ballot_kind={} name_key={}", self.ballot_kind, self.name_key));
        }
        out
    }
}

/// One deputy-level identity that both sides state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpotCheck {
    /// Printed name both sides use (the roster's parliamentary name when it
    /// published one, A6).
    pub name: String,
    /// Our official full name (audit).
    pub deputy_name: String,
    /// Our deputy id (audit).
    pub deputy_id: String,
    /// The source bucket that states this individual.
    pub source_bucket: String,
    /// `roll_call` or `recorded_divergence` (A4 §8).
    pub ballot_kind: String,
    /// `full_name` or `parliamentary_name` (A4.1).
    pub name_key: String,
}

/// The result of comparing one vote on both sides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verdict {
    /// `pass` or `mismatch` (the other statuses belong to the orchestrator).
    pub status: &'static str,
    /// Our group blocks counted by stored FR-6 value.
    pub our_blocks: Counts,
    /// Our deputy-level rows counted by stored FR-6 value.
    pub our_ballots: Counts,
    /// The source's group entries counted by bucket.
    pub source_blocks: Counts,
    /// The source's named individuals counted by bucket.
    pub source_people: Counts,
    /// Identities that were checked and agreed (A4 §8 evidence).
    pub spot_checks: Vec<SpotCheck>,
    /// Findings against our data (empty on a pass).
    pub discrepancies: Vec<Discrepancy>,
    /// Coverage observations — never a failure (A3/A4, `not_covered` rule).
    pub notes: Vec<String>,
}

/// Per-state counts (a map so the JSON report is stable and diffable).
pub type Counts = std::collections::BTreeMap<String, i64>;

/// Our group blocks, counted by stored value.
pub fn block_counts(blocks: &[GroupBlock]) -> Counts {
    let mut out = Counts::new();
    for block in blocks {
        *out.entry(block.vote.clone()).or_default() += 1;
    }
    out
}

/// Our deputy-level rows, counted by stored value.
pub fn ballot_counts(ballots: &[BallotRow]) -> Counts {
    let mut out = Counts::new();
    for row in ballots {
        *out.entry(row.vote.clone()).or_default() += 1;
    }
    out
}

/// The source's entries per bucket, groups or named individuals.
pub fn bucket_counts(source: &SourceVote, people: bool) -> Counts {
    let mut out = Counts::new();
    for bucket in &source.buckets {
        let hits = bucket.entries.iter().filter(|entry| matches!(entry, Entry::Person { .. }) == people).count();
        if hits > 0 {
            *out.entry(bucket.field.to_string()).or_default() += hits as i64;
        }
    }
    out
}
