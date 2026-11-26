//! The independent source t8 measures against (FR-28). openAR
//! (`api.openar.pt` — the openAR project's public API over the AR open-data
//! programme) is the spec's preferred source. `src/ingestion/LICENSE.md`
//! fixes it, like every third-party dataset, as **verification-only**: nothing
//! fetched here is stored as data or re-published; it is compared in-process
//! and written to the audit log as counts plus the source URL.
//!
//! It is deliberately NOT our own API — reading PTrack back would make the
//! check circular (non-circularity, FR-28). The module owns its own `reqwest`
//! client (A5: reqwest is sanctioned, rustls, default-features off), never
//! touches the database, and never runs in a request path (AD-4, NFR-10).
//!
//! A2 split (200-line limit): shapes here, the polite HTTP client in
//! [`openar`], the JSON reading in [`parse`]; public surface unchanged.
//!
//! ## Second-source reachability (measured from this box, 2026-11-26)
//!
//! The spec's fallback order is openar.pt → quemvotou.pt → parlamentodb.
//! `api.openar.pt` answers `200` (implemented below). `openar.pt` answers
//! `200` but is the docs site, no API surface. `quemvotou.pt` answers `200`
//! for its app HTML and `404` on every `/api/votacoes*` path tried — no
//! machine-readable endpoint exists to check against. `parlamentodb.eu` fails
//! DNS. The tool therefore implements one live source and reports
//! per-legislature non-coverage instead of inventing a fetch against a host
//! that publishes no such surface.

pub mod openar;
mod parse;

pub use openar::OpenAr;
pub use parse::{parse_vote, BUCKETS};

/// One item of one source bucket, classified by the published AR shapes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// `PSD` or `86-PSD`: a group block, count stated only when printed.
    Group { acronym: String, count: Option<i32> },
    /// `Maria Silva (PS)`: an individual the source names in this bucket.
    Person { name: String, acronym: String },
}

/// One bucket of the source's record for one vote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bucket {
    /// Source field name (`aFavor`, `contra`, `abstencao`, `ausencias`).
    pub field: &'static str,
    /// The AR line label the source parsed into that field.
    pub label: &'static str,
    /// FR-6 state the source claims by using that field.
    pub claimed: &'static str,
    /// Group blocks and named individuals, in the source's own order.
    pub entries: Vec<Entry>,
}

/// The independent record for one vote, as fetched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceVote {
    /// URL the record came from (auditable; the report prints it).
    pub url: String,
    /// Source-side vote identifier (must equal our roll call id).
    pub id: String,
    /// Published outcome value (Portuguese value, NFR-11).
    pub outcome: Option<String>,
    /// One entry per stated bucket; empty when the source printed none.
    pub buckets: Vec<Bucket>,
}

impl SourceVote {
    /// Every individual the source names, with its bucket.
    pub fn people(&self) -> Vec<(String, String, &'static str)> {
        let mut out = Vec::new();
        for bucket in &self.buckets {
            for entry in &bucket.entries {
                if let Entry::Person { name, acronym } = entry {
                    out.push((name.clone(), acronym.clone(), bucket.field));
                }
            }
        }
        out
    }

    /// The bucket labels the source states for one group acronym.
    pub fn groups_of(&self, acronym: &str) -> Vec<&'static str> {
        let mut out = Vec::new();
        for bucket in &self.buckets {
            if bucket.entries.iter().any(|entry| matches!(entry,
                Entry::Group { acronym: group, .. } if group == acronym)) {
                out.push(bucket.field);
            }
        }
        out
    }
}
