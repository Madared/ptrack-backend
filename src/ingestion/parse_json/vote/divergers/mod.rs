//! Recorded divergers (tech-lead ruling A4 §1): the individuals the AR
//! explicitly names inside a roll call's `detalhe` as having voted apart
//! from their group. These are official-record facts — printed, not
//! inferred — and they are the ONLY deputy-level data the JSON export
//! states. Extraction rules, all binding here:
//!
//! - only explicitly named individuals (name + parenthetical acronym);
//!   group acronyms, counts and outcome labels never produce a ballot row;
//! - the vote state comes from the enclosing line label only, mapped through
//!   the single FR-6 table (`VoteKind::from_raw`) — never defaulted;
//! - identity is resolved through [`DeputyIndex`] (lookup, never guess);
//! - every skipped printed item is counted under an A4 reason code and never
//!   guessed into a row; a malformed `detalhe` is a warning, not an error.

use std::collections::HashMap;

use super::blocks::{Classified, Item};
use crate::db::ingest::{InitiativeRows, SkipTelemetry};
use crate::domain::{BallotSource, VoteKind, VoteRecord};
use crate::ingestion::deputy_index::{DeputyIndex, Resolution};

/// Chair / presiding and attendance roll-call lines record duties or
/// presence, not ballots (A4 §1 `non_person_label`). Matched on the
/// normalized label prefix.
const NON_PERSON_LABELS: [&str; 5] =
    ["preside", "presidente", "mesa", "deputados presentes", "orden de trabalhos"];

/// Write the named individuals of one roll call as `recorded_divergence`
/// ballots. `classified` is the shared pass over `detalhe` (blocks.rs);
/// `roll_call_has_nominal_list` guards A4 §6: a roll call that published a
/// full nominal list never also gets divergence rows — the same deputy
/// must not be counted twice.
pub(super) fn diverger_rows(
    roll_call_id: &str,
    legislature_id: &str,
    classified: &Classified,
    index: &DeputyIndex,
    roll_call_has_nominal_list: bool,
    rows: &mut InitiativeRows,
) {
    let telemetry = &mut rows.telemetry;
    for fragment in &classified.unlabelled {
        telemetry.skip(SkipTelemetry::NO_LABEL_CONTEXT, fragment);
    }
    for fragment in &classified.malformed {
        telemetry.skip(SkipTelemetry::MALFORMED_ITEM, fragment);
    }
    if roll_call_has_nominal_list {
        return;
    }
    let persons: Vec<&Item> = classified.items.iter().filter(|i| matches!(i, Item::Person { .. })).collect();
    // Every name printed with more than one distinct state in one roll call
    // is a source anomaly: skip ALL its occurrences, never last-write-wins
    // (A4 §1 `duplicate_deputy_name`).
    let disputed = disputed_names(&persons);
    for item in persons {
        publish_person(roll_call_id, legislature_id, item, &disputed, index, rows);
    }
}

/// One printed person item: anomaly guards first, then the identity
/// lookup, then the row (or the counted skip).
fn publish_person(
    roll_call_id: &str,
    legislature_id: &str,
    item: &Item,
    disputed: &std::collections::HashSet<String>,
    index: &DeputyIndex,
    rows: &mut InitiativeRows,
) {
    let Item::Person { label, printed, name, acronym } = item else { return };
    if disputed.contains(&norm_key(name)) {
        return rows.telemetry.skip(SkipTelemetry::DUPLICATE_NAME, printed);
    }
    if is_non_person_label(label) {
        return rows.telemetry.skip(SkipTelemetry::NON_PERSON_LABEL, printed);
    }
    let resolution = index.resolve(legislature_id, name, acronym);
    apply_resolution(roll_call_id, label, printed, acronym, resolution, rows);
}

/// The row-or-skip decision for one identity resolution. A wrong match
/// attributes a political vote to the wrong person, strictly worse than a
/// skip: only `Unique` ever writes a row (NFR-3, NFR-11).
fn apply_resolution(
    roll_call_id: &str,
    label: &str,
    printed: &str,
    acronym: &str,
    resolution: Resolution,
    rows: &mut InitiativeRows,
) {
    match resolution {
        Resolution::Unique { candidate, key } => rows.ballots.push(VoteRecord {
            votacao_id: roll_call_id.to_string(),
            deputado_id: candidate.deputy_id,
            vote: VoteKind::from_raw(label).0,
            raw_vote: VoteKind::from_raw(label).1,
            party_acronym: Some(acronym.to_string()),
            vote_source: BallotSource::RecordedDivergence,
            provenance: Some(provenance_of(printed, label)),
            name_key: key,
        }),
        Resolution::Unknown => rows.telemetry.skip(SkipTelemetry::UNKNOWN_DEPUTY, printed),
        Resolution::Ambiguous => rows.telemetry.skip(SkipTelemetry::AMBIGUOUS_NAME, printed),
        Resolution::PartyMismatch => rows.telemetry.skip(SkipTelemetry::PARTY_MISMATCH, printed),
        // A4.1 1c.3: both spellings resolve to different people; the
        // ids go into the example fragment for the gap report.
        Resolution::Conflicting { full_id, short_id } => rows.telemetry.skip(
            SkipTelemetry::CONFLICTING_NAME_KEY,
            &format!("{printed} -> full {full_id} vs short {short_id}"),
        ),
    }
}

/// The provenance sentence: the printed fragment and the label it appeared
/// under, verbatim (A4 §4). Everything else about the row is derived.
fn provenance_of(printed: &str, label: &str) -> String {
    format!("{printed} under \"{label}\"")
}

/// Names printed under two distinct states of one roll call.
fn disputed_names(persons: &[&Item]) -> std::collections::HashSet<String> {
    let mut first: HashMap<String, String> = HashMap::new();
    let mut disputed = std::collections::HashSet::new();
    for person in persons {
        let Item::Person { label, name, .. } = person else { continue };
        match first.get(&norm_key(name)) {
            Some(seen) if *seen != norm_key(label) => {
                disputed.insert(norm_key(name));
            }
            None => {
                first.insert(norm_key(name), norm_key(label));
            }
            _ => {}
        }
    }
    disputed
}

fn norm_key(value: &str) -> String {
    crate::domain::norm::norm(value)
}

fn is_non_person_label(label: &str) -> bool {
    let key = norm_key(label);
    NON_PERSON_LABELS.iter().any(|prefix| key.starts_with(prefix))
}


#[cfg(test)]
mod tests;
