//! Party-level blocks of one roll call (A3/A4 §2): the `detalhe` tally lines
//! plus the `ausencias` group list. The AR publishes group tallies and named
//! individuals on the SAME lines, so the item classifier here is shared with
//! [`super::divergers`]: exactly one pass over the printed text, and every
//! item is classified as group, person, or ignored-with-a-reason.
//!
//! Blocks go to `party_block_votes` and are NEVER expanded into ballot rows:
//! that would publish inferred data as an official record (NFR-3) and make
//! FR-28's cross-check circular (A3). Owned by t5.

use super::RawRollCall;
use crate::db::ingest::{InitiativeRows, PartyVoteRow};
use crate::domain::norm::norm;
use crate::domain::{VoteKind, VoteRecord};
use crate::ingestion::parse_json::{note, opaque, text};

/// The AR's spelling of "this group was not present" in `ausencias`.
const ABSENT_LABEL: &str = "Ausente";

/// One classified `detalhe` item on a `label: items` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Item {
    /// `PSD` or `86-PSD`: a group block, count stated only when printed.
    Group { label: String, acronym: String, count: Option<i32> },
    /// `Maria Silva (PS)`: an explicitly named individual (A4 §1).
    Person { label: String, printed: String, name: String, acronym: String },
}

/// Split the tag-stripped `detalhe` into classified items. The two skip
/// classes keep their reason distinct for telemetry (A4 §1): items printed
/// on a line with no `label:` prefix are `no_label_context`, items on a
/// labelled line that match no published shape are `malformed_item`.
#[derive(Debug, Default)]
pub(super) struct Classified {
    pub(super) items: Vec<Item>,
    pub(super) unlabelled: Vec<String>,
    pub(super) malformed: Vec<String>,
}

pub(super) fn classify(detail: &Option<String>) -> Classified {
    let mut out = Classified::default();
    let Some(raw) = detail else { return out };
    for line in strip_tags(raw).lines() {
        let Some((label, groups)) = line.split_once(':') else {
            if !line.trim().is_empty() {
                out.unlabelled.extend(split_items(line).map(str::to_string));
            }
            continue;
        };
        let (label, groups) = (label.trim(), groups.trim());
        if label.is_empty() || groups.is_empty() {
            continue;
        }
        for printed in split_items(groups) {
            match shape_of(label, printed) {
                Some(item) => out.items.push(item),
                // A bare number is not a group and not a person (A4 §2
                // "count-less but noise-free"): it is dropped silently;
                // anything else is counted as malformed.
                None if !printed.trim().parse::<i32>().is_ok() => {
                    out.malformed.push(printed.to_string());
                }
                None => {}
            }
        }
    }
    out
}

/// The published shape of one comma-separated item.
fn shape_of(label: &str, printed: &str) -> Option<Item> {
    let printed = printed.trim();
    if printed.is_empty() || printed.parse::<i32>().is_ok() {
        return None;
    }
    if let Some(rest) = printed.strip_suffix(')') {
        let (name, acronym) = rest.split_once('(')?;
        let (name, acronym) = (name.trim(), acronym.trim());
        if !name.is_empty() && is_acronym(acronym) && !is_acronym(name) {
            return Some(Item::Person {
                label: label.to_string(),
                printed: printed.to_string(),
                name: name.to_string(),
                acronym: acronym.to_string(),
            });
        }
        return None;
    }
    if is_acronym(printed) {
        return Some(Item::Group {
            label: label.to_string(),
            acronym: printed.to_string(),
            count: None,
        });
    }
    // `86-PSD`: the published count glued to the acronym (A4 §2 defect fix).
    let (head, acronym) = printed.split_once('-')?;
    let count = head.parse::<i32>().ok()?;
    if !is_acronym(acronym) {
        return None;
    }
    Some(Item::Group { label: label.to_string(), acronym: acronym.to_string(), count: Some(count) })
}

/// Acronyms are short, letter-leading tokens without spaces; two-letter
/// names are never persons. Keeps `CDS-PP`/`IL` groups and `L` out of the
/// person branch.
fn is_acronym(value: &str) -> bool {
    !value.is_empty()
        && value.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && value.split_whitespace().count() == 1
        && value.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.')
}

/// Comma split, whitespace-trimmed, empties dropped.
fn split_items(line: &str) -> impl Iterator<Item = &str> {
    line.split(',').map(str::trim).filter(|v| !v.is_empty())
}

/// Drop the AR's `<I>`/`<BR>` markup, `<BR>` becoming a line break. Nothing
/// else is rewritten: the raw HTML stays in `raw_fetch` only (A3).
pub(super) fn strip_tags(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '<' {
            out.push(c);
            continue;
        }
        let mut tag = String::new();
        for next in chars.by_ref() {
            if next == '>' {
                break;
            }
            tag.push(next);
        }
        if norm(&tag) == "br" {
            out.push('\n');
        }
    }
    out
}

/// Party block rows: the classified group items plus the `ausencias` list.
pub(super) fn blocks_of(
    roll_call_id: &str,
    items: &[Item],
    vote: &RawRollCall,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    for item in items {
        let Item::Group { label, acronym, count } = item else { continue };
        let (kind, raw) = VoteKind::from_raw(label);
        if kind == VoteKind::Other {
            note(warnings, &format!("unmapped AR block label: {}", norm(label)));
        }
        rows.party_votes.push(PartyVoteRow {
            roll_call_id: roll_call_id.to_string(),
            party_acronym: acronym.clone(),
            vote: kind,
            raw_vote: raw,
            member_count: *count,
        });
    }
    for absent in &vote.absences {
        if let Some(acronym) = text(absent) {
            rows.party_votes.push(PartyVoteRow {
                roll_call_id: roll_call_id.to_string(),
                party_acronym: acronym,
                vote: VoteKind::from_raw(ABSENT_LABEL).0,
                raw_vote: None,
                member_count: None,
            });
        }
    }
}

/// Ballots of a full nominal list (`DetalheVotacao`, carrier of A3.1):
/// written exactly as stated — no completion, no substitution. A ballot
/// naming no cad id is dropped; there is no key to publish it under.
pub(super) fn ballots_of(roll_call_id: &str, vote: &RawRollCall, rows: &mut InitiativeRows) {
    for ballot in &vote.ballots {
        let (Some(deputado_id), Some(stated)) = (opaque(&ballot.registration_id), text(&ballot.vote)) else { continue };
        let (kind, raw) = VoteKind::from_raw(&stated);
        rows.ballots.push(VoteRecord {
            votacao_id: roll_call_id.to_string(),
            deputado_id,
            vote: kind,
            raw_vote: raw,
            party_acronym: text(&ballot.acronym),
            vote_source: crate::domain::BallotSource::RollCall,
            provenance: None,
            name_key: crate::domain::NameKey::default(),
        });
    }
}

