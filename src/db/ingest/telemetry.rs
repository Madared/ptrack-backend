//! A4 §1 skip-and-log telemetry: every printed item the divergence
//! extractor could not publish is counted here under a fixed reason code,
//! with one example fragment kept for the CLI run summary (AC11).


use std::collections::BTreeMap;
/// Skip-and-log telemetry for one recorded-divergence extraction (A4 §1):
/// every skipped item is counted under a fixed reason code, with one example
/// fragment kept for the run summary (AC11). The codes are the A4 vocabulary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkipTelemetry {
    skipped: u32,
    reasons: BTreeMap<String, u32>,
    examples: BTreeMap<String, String>,
}

impl SkipTelemetry {
    /// A4 reason code: an item printed on a line with no label.
    pub const NO_LABEL_CONTEXT: &str = "no_label_context";
    /// A4 reason code: two candidates share the name and the acronym cannot
    /// narrow them to one.
    pub const AMBIGUOUS_NAME: &str = "ambiguous_name";
    /// A4 reason code: the name matches no deputy of this legislature
    /// (including every diverger of a run without a deputy index).
    pub const UNKNOWN_DEPUTY: &str = "unknown_deputy";
    /// A4 reason code: the same name appears twice in one roll call with two
    /// different states; all occurrences are skipped, never merged.
    pub const DUPLICATE_NAME: &str = "duplicate_deputy_name";
    /// A4 reason code: the item matches none of the published shapes.
    pub const MALFORMED_ITEM: &str = "malformed_item";
    /// A4 reason code: chair/presiding lines record duties, not ballots.
    pub const NON_PERSON_LABEL: &str = "non_person_label";
    /// A4 reason code: the printed acronym contradicts every candidate of
    /// that name; the row is never re-attributed to another group.
    pub const PARTY_MISMATCH: &str = "party_mismatch";
    /// A4.1 reason code: both name keys match, but different deputies; the
    /// row is skipped with both ids in the example, never picked.
    pub const CONFLICTING_NAME_KEY: &str = "conflicting_name_key";

    /// True when no item was skipped.
    pub fn is_empty(&self) -> bool {
        self.skipped == 0
    }

    /// Count one skipped printed item under its reason code and keep the
    /// first example fragment seen for it.
    pub fn skip(&mut self, reason: &str, fragment: &str) {
        self.skipped += 1;
        *self.reasons.entry(reason.to_string()).or_insert(0) += 1;
        let trimmed: String = fragment.chars().take(140).collect();
        self.examples.entry(reason.to_string()).or_insert(trimmed);
    }

    /// Total skipped items.
    pub fn skipped(&self) -> u32 {
        self.skipped
    }

    /// Reason code -> count, the `skip_reasons` object of
    /// `ingestion_freshness.row_count_detail`.
    pub fn reasons(&self) -> &BTreeMap<String, u32> {
        &self.reasons
    }

    /// One example fragment per non-zero reason code, English summary lines
    /// for the CLI run output (AC11).
    pub fn summary_lines(&self) -> Vec<String> {
        self.reasons
            .iter()
            .map(|(code, count)| {
                let example = self
                    .examples
                    .get(code)
                    .map(|e| format!(", example: `{e}`"))
                    .unwrap_or_default();
                format!("divergence skipped ({code}): {count} item(s){example}")
            })
            .collect()
    }
}

