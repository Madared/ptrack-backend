//! Pure comparison for FR-28: our recorded state for one roll call against the
//! independent source's record of the same vote. No I/O here — the source
//! shape comes from [`super::sources`], our rows from [`crate::db::quality`],
//! the verdict shapes from [`super::verdict`] (re-exported below, same public
//! surface as before the A2 split), orchestration from [`super`].
//!
//! Two granularities, because the record has two (tech-lead A3/A4): group
//! level (our `party_block_votes` vs the source's bucket for the acronym) and
//! deputy level (our `ballots` vs the named individuals, spot-checked ≥ 3 with
//! `ballot_kind`/`name_key` on every finding, A4 §8). A group-level-only roll
//! call is never a discrepancy for lacking deputy rows, and a subject the
//! source does not list is a note, never a failure (FR-28 `not_covered`).
//! States compare as PUBLISHED, never re-mapped: `domain::vote::from_raw`
//! stays the single mapping table (decision 6); this module adds none.

#[cfg(test)]
mod tests;

use crate::db::quality::{BallotRow, GroupBlock};
use crate::domain::norm::norm;

use super::sources::{Bucket, Entry, SourceVote};

// A2 split: the verdict shapes live in `super::verdict`; re-exported here so
// `crosscheck::compare::*` keeps exactly its pre-split public surface.
pub use super::verdict::{
    ballot_counts, block_counts, bucket_counts, Counts, Discrepancy, SpotCheck, Verdict,
    SPOT_CHECK_LIMIT,
};

/// Compare one roll call: `our_result` is `roll_calls.result` as stored.
pub fn compare(
    our_result: Option<&str>,
    blocks: &[GroupBlock],
    ballots: &[BallotRow],
    source: &SourceVote,
) -> Verdict {
    let mut discrepancies = Vec::new();
    let mut notes = Vec::new();
    outcome_finding(our_result, source, &mut discrepancies);
    block_findings(blocks, source, &mut discrepancies, &mut notes);
    let spot_checks = ballot_findings(ballots, source, &mut discrepancies, &mut notes);
    Verdict {
        status: if discrepancies.is_empty() { "pass" } else { "mismatch" },
        our_blocks: block_counts(blocks),
        our_ballots: ballot_counts(ballots),
        source_blocks: bucket_counts(source, false),
        source_people: bucket_counts(source, true),
        spot_checks,
        discrepancies,
        notes,
    }
}

/// The published outcome string: both records state it verbatim.
fn outcome_finding(our_result: Option<&str>, source: &SourceVote, out: &mut Vec<Discrepancy>) {
    let ours = our_result.unwrap_or("");
    let theirs = source.outcome.as_deref().unwrap_or("");
    if ours.is_empty() || theirs.is_empty() || norm(ours) == norm(theirs) {
        return;
    }
    out.push(Discrepancy {
        kind: "outcome".into(),
        subject: "result".into(),
        ours: ours.to_string(),
        theirs: theirs.to_string(),
        ballot_kind: String::new(),
        name_key: String::new(),
    });
}

/// Group blocks: every acronym we state must sit in the bucket the source
/// states for it; a block the source does not list is a note (coverage).
fn block_findings(
    blocks: &[GroupBlock],
    source: &SourceVote,
    out: &mut Vec<Discrepancy>,
    notes: &mut Vec<String>,
) {
    for block in blocks {
        let claimed: Vec<&Bucket> = source.buckets.iter().filter(|bucket| states_group(bucket, &block.party_acronym)).collect();
        if claimed.iter().any(|bucket| agrees(bucket, &block.vote, block.raw_vote.as_deref())) {
            continue;
        }
        let buckets = claimed.iter().map(|bucket| bucket.field).collect::<Vec<_>>();
        if buckets.is_empty() {
            notes.push(format!("group {}: not listed by the source", block.party_acronym));
            continue;
        }
        out.push(Discrepancy {
            kind: "group".into(),
            subject: block.party_acronym.clone(),
            ours: stated(&block.vote, block.raw_vote.as_deref()),
            theirs: buckets.join(","),
            ballot_kind: String::new(),
            name_key: String::new(),
        });
    }
}

/// Deputy-level spot-check: identity plus bucket agreement, with the A4 §8
/// keys on every line. A person the source does not name is a note, never a
/// failure — the source's coverage of named individuals is not our data's
/// verdict (FR-28 `not_covered` rule).
fn ballot_findings(
    ballots: &[BallotRow],
    source: &SourceVote,
    out: &mut Vec<Discrepancy>,
    notes: &mut Vec<String>,
) -> Vec<SpotCheck> {
    let people = source.people();
    if people.is_empty() && !ballots.is_empty() {
        notes.push(format!(
            "source names no individuals for this vote: {} of our deputy rows are unverifiable",
            ballots.len()
        ));
        return Vec::new();
    }
    let mut checked = Vec::new();
    for row in ballots.iter().take(SPOT_CHECK_LIMIT) {
        let printed = row.short_name.clone().unwrap_or_else(|| row.name.clone());
        match find_person(&people, row, &printed) {
            Some((_, _, bucket)) if agrees_with_vote(source, bucket, &row.vote, row.raw_vote.as_deref()) => {
                checked.push(SpotCheck {
                    name: printed,
                    deputy_name: row.name.clone(),
                    deputy_id: row.deputy_id.clone(),
                    source_bucket: bucket.to_string(),
                    ballot_kind: row.ballot_kind.clone(),
                    name_key: row.name_key.clone(),
                });
            }
            Some((_, _, bucket)) => out.push(ballot_finding(row, &printed, bucket)),
            None => notes.push(format!("{}: not named by the source", printed)),
        }
    }
    checked
}

/// The source entry that states this deputy: by printed name first (the
/// parliamentary name of the checked roster, else the official name for a
/// `full_name` key), then by an acronym-scoped unique candidate.
fn find_person<'a>(
    people: &'a [(String, String, &'static str)],
    row: &BallotRow,
    printed: &str,
) -> Option<&'a (String, String, &'static str)> {
    if let Some(hit) = people.iter().find(|(name, _, _)| norm(name) == norm(printed)) {
        return Some(hit);
    }
    if row.name_key == "parliamentary_name" {
        return None;
    }
    people
        .iter()
        .find(|(name, acronym, _)| norm(name) == norm(&row.name) && norm(acronym) == norm_of_party(row))
}

/// Our affiliation at vote time, normalized (empty when the record omits it).
fn norm_of_party(row: &BallotRow) -> String {
    row.party_acronym.as_deref().map(norm).unwrap_or_default()
}

/// One deputy-level disagreement.
fn ballot_finding(row: &BallotRow, printed: &str, bucket: &str) -> Discrepancy {
    Discrepancy {
        kind: "ballot".into(),
        subject: printed.to_string(),
        ours: stated(&row.vote, row.raw_vote.as_deref()),
        theirs: bucket.to_string(),
        ballot_kind: row.ballot_kind.clone(),
        name_key: row.name_key.clone(),
    }
}

/// Does this source bucket state what our row states?
fn agrees(bucket: &Bucket, vote: &str, raw_vote: Option<&str>) -> bool {
    if vote != "other" {
        return bucket.claimed == vote;
    }
    raw_vote.is_some_and(|label| norm(label) == norm(bucket.label))
}

/// The same question for a bucket named by its source field.
fn agrees_with_vote(source: &SourceVote, field: &str, vote: &str, raw_vote: Option<&str>) -> bool {
    source.buckets.iter().any(|bucket| bucket.field == field && agrees(bucket, vote, raw_vote))
}

/// Does this bucket list `acronym` as a group entry?
fn states_group(bucket: &Bucket, acronym: &str) -> bool {
    bucket.entries.iter().any(|entry| matches!(entry,
        Entry::Group { acronym: group, .. } if norm(group) == norm(acronym)))
}

/// Report text for one state: the verbatim label when the row carries one.
fn stated(vote: &str, raw_vote: Option<&str>) -> String {
    raw_vote.map_or_else(|| vote.to_string(), |label| format!("{vote} \"{label}\""))
}
