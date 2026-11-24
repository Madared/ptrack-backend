//! Skip-with-reason counters for the historical XML normalizer (FR-9): a
//! node the field map cannot publish is COUNTED under a fixed reason and
//! reported once per run — never a fatal error, never a silent drop, never
//! a guess (NFR-11). The reasons are English identifiers; the counts are
//! what `/meta`-adjacent run telemetry and the CLI log carry.

use std::collections::BTreeMap;

/// Reason code -> count, for one normalization pass over one payload.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Notes {
    counts: BTreeMap<String, u32>,
}

impl Notes {
    /// Count one skipped, unrecognised or unexpected node.
    pub fn skip(&mut self, reason: &str) {
        *self.counts.entry(reason.to_string()).or_insert(0) += 1;
    }

    /// Add every count of `other` (one payload after another, one family
    /// after another) keeping the merged map deduplicated.
    pub fn merge(&mut self, other: &Notes) {
        for (reason, count) in &other.counts {
            *self.counts.entry(reason.clone()).or_insert(0) += *count;
        }
    }

    /// The reason codes seen, sorted and stable for tests and logs.
    pub fn reasons(&self) -> impl Iterator<Item = &str> {
        self.counts.keys().map(String::as_str)
    }

    /// One warning line per reason: the run log stays readable no matter
    /// how many nodes of one kind a 100 MB export holds.
    pub fn warnings(&self) -> Vec<String> {
        self.counts
            .iter()
            .map(|(reason, count)| format!("xml {reason}: {count} node(s)"))
            .collect()
    }

    /// The reasons and counts in one line (the failure message of a run).
    pub fn summary(&self) -> String {
        self.warnings().join("; ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_aggregate_per_reason_and_report_once() {
        let mut notes = Notes::default();
        notes.skip("unmapped_element[IniFoo]");
        notes.skip("unmapped_element[IniFoo]");
        notes.skip("unexpected_root[html]");
        assert_eq!(
            notes.warnings(),
            vec![
                "xml unexpected_root[html]: 1 node(s)".to_string(),
                "xml unmapped_element[IniFoo]: 2 node(s)".to_string(),
            ]
        );
    }

    #[test]
    fn merged_notes_sum_their_counts_and_stay_deduplicated() {
        let mut left = Notes::default();
        left.skip("unmapped_element[Foo]");
        let mut right = Notes::default();
        right.skip("unmapped_element[Foo]");
        right.skip("unexpected_child[Bar]");
        left.merge(&right);
        assert_eq!(
            left.warnings(),
            vec![
                "xml unexpected_child[Bar]: 1 node(s)".to_string(),
                "xml unmapped_element[Foo]: 2 node(s)".to_string(),
            ]
        );
        assert!(left.reasons().count() == 2);
        assert_eq!(Notes::default().reasons().count(), 0);
    }

    #[test]
    fn reasons_can_be_matched_by_code() {
        let mut notes = Notes::default();
        notes.skip("unexpected_root[html]");
        assert!(notes.reasons().any(|reason| reason.starts_with("unexpected_root")));
    }
}
