//! Compare-logic unit tests (FR-28 AC1): exact match, count mismatch, the
//! five-value vocabulary, group-block exclusion (A3/A4), the `other`/`raw_vote`
//! ballot, and the A4 §8 `ballot_kind`/`name_key` emission. Offline, pure.

use super::*;
use crate::crosscheck::sources::{BUCKETS, Bucket, Entry, SourceVote};
use crate::db::quality::{BallotRow, GroupBlock};

/// One source bucket, its label/claim read from the BUCKETS table.
fn bucket(field: &str, entries: Vec<Entry>) -> Bucket {
    let (f, label, claimed) = BUCKETS.iter().find(|b| b.0 == field).copied().expect("bucket");
    Bucket { field: f, label, claimed, entries }
}

fn group(acronym: &str) -> Entry {
    Entry::Group { acronym: acronym.into(), count: None }
}

fn person(name: &str, acronym: &str) -> Entry {
    Entry::Person { name: name.into(), acronym: acronym.into() }
}

fn source(outcome: &str, buckets: Vec<Bucket>) -> SourceVote {
    SourceVote {
        url: "https://api.openar.pt/v1/votacoes/1?iniciativa_id=2".into(),
        id: "1".into(),
        outcome: Some(outcome.into()),
        buckets,
    }
}

fn block(acronym: &str, vote: &str, raw: Option<&str>) -> GroupBlock {
    GroupBlock { party_acronym: acronym.into(), vote: vote.into(), raw_vote: raw.map(str::to_string), member_count: None }
}

fn ballot(name: &str, short: Option<&str>, vote: &str, raw: Option<&str>, kind: &str, key: &str) -> BallotRow {
    BallotRow {
        deputy_id: name.to_lowercase().replace(' ', "-"),
        name: name.into(),
        short_name: short.map(str::to_string),
        party_acronym: Some("PS".into()),
        vote: vote.into(),
        raw_vote: raw.map(str::to_string),
        ballot_kind: kind.into(),
        name_key: key.into(),
    }
}

#[test]
fn exact_match_passes_with_both_granularities_and_spot_checks() {
    let vote = source("Aprovado", vec![
        bucket("aFavor", vec![group("PSD"), person("Ana Silva", "PS")]),
        bucket("contra", vec![group("CH")]),
    ]);
    let blocks = [block("PSD", "favorable", None), block("CH", "against", None)];
    let ballots = [ballot("Ana Silva", None, "favorable", None, "roll_call", "full_name")];
    let verdict = compare(Some("Aprovado"), &blocks, &ballots, &vote);
    assert_eq!(verdict.status, "pass");
    assert!(verdict.discrepancies.is_empty());
    assert_eq!(verdict.spot_checks.len(), 1, "the named deputy was spot-checked");
    assert_eq!(verdict.our_blocks["favorable"], 1);
    assert_eq!(verdict.source_people["aFavor"], 1);
}

#[test]
fn outcome_difference_is_an_mismatch_finding() {
    let vote = source("Rejeitado", vec![bucket("aFavor", vec![group("PSD")])]);
    let blocks = [block("PSD", "favorable", None)];
    let verdict = compare(Some("Aprovado"), &blocks, &[], &vote);
    assert_eq!(verdict.status, "mismatch");
    assert_eq!(verdict.discrepancies[0].kind, "outcome");
    assert_eq!(verdict.discrepancies[0].theirs, "Rejeitado");
}

#[test]
fn group_in_another_bucket_is_a_count_mismatch_finding() {
    let vote = source("Aprovado", vec![
        bucket("aFavor", vec![group("PSD")]),
        bucket("contra", vec![group("PS")]),
    ]);
    let blocks = [block("PSD", "favorable", None), block("PS", "favorable", None)];
    let verdict = compare(Some("Aprovado"), &blocks, &[], &vote);
    assert_eq!(verdict.status, "mismatch");
    let finding = verdict.discrepancies.iter().find(|d| d.subject == "PS").expect("PS finding");
    assert_eq!(finding.kind, "group");
    assert_eq!(finding.theirs, "contra");
}

#[test]
fn group_the_source_does_not_list_is_a_note_never_a_finding() {
    let vote = source("Aprovado", vec![bucket("aFavor", vec![group("PSD")])]);
    let blocks = [block("PSD", "favorable", None), block("IL", "favorable", None)];
    let verdict = compare(Some("Aprovado"), &blocks, &[], &vote);
    assert_eq!(verdict.status, "pass", "source coverage is not our data's verdict");
    assert!(verdict.notes.iter().any(|n| n.contains("IL")));
}

#[test]
fn group_level_only_vote_without_ballots_is_never_a_discrepancy_a3() {
    let vote = source("Aprovado", vec![bucket("aFavor", vec![group("PSD")])]);
    let blocks = [block("PSD", "favorable", None)];
    let verdict = compare(Some("Aprovado"), &blocks, &[], &vote);
    assert_eq!(verdict.status, "pass");
    assert!(verdict.notes.is_empty(), "no ballots, so nothing to call unverifiable");
}

#[test]
fn named_ballots_the_source_omits_entirely_become_one_note_not_findings() {
    let vote = source("Aprovado", vec![bucket("aFavor", vec![group("PS")])]);
    let ballots = [ballot("Ana Silva", None, "favorable", None, "roll_call", "full_name")];
    let verdict = compare(Some("Aprovado"), &[], &ballots, &vote);
    assert_eq!(verdict.status, "pass");
    assert_eq!(verdict.notes.len(), 1, "one unverifiable note, not one per deputy");
}

#[test]
fn other_ballot_compares_by_verbatim_label_not_by_remap() {
    let vote = source("Aprovado", vec![bucket("abstencao", vec![person("Ana Silva", "PS")])]);
    let agreed = ballot("Ana Silva", None, "other", Some("Abstenção"), "recorded_divergence", "full_name");
    let verdict = compare(Some("Aprovado"), &[], &[agreed.clone()], &vote);
    assert_eq!(verdict.status, "pass", "`other` with the bucket's own label agrees");
    let wrong = ballot("Ana Silva", None, "other", Some("n/i"), "recorded_divergence", "full_name");
    let verdict = compare(Some("Aprovado"), &[], &[wrong], &vote);
    assert_eq!(verdict.status, "mismatch", "a different verbatim label is a finding");
    assert!(verdict.discrepancies[0].ours.contains("\"n/i\""));
}

#[test]
fn ballot_finding_carries_ballot_kind_and_name_key_a4_section8() {
    let vote = source("Aprovado", vec![bucket("contra", vec![person("Ana Silva", "PS")])]);
    let ballots = [ballot("Ana Silva", None, "favorable", None, "recorded_divergence", "parliamentary_name")];
    let verdict = compare(Some("Aprovado"), &[], &ballots, &vote);
    let finding = &verdict.discrepancies[0];
    assert_eq!(finding.kind, "ballot");
    assert_eq!(finding.ballot_kind, "recorded_divergence");
    assert_eq!(finding.name_key, "parliamentary_name");
    assert!(finding.line().contains("ballot_kind=recorded_divergence name_key=parliamentary_name"));
}

#[test]
fn spot_checks_stop_at_the_limit_but_stay_deterministic() {
    let mut people = Vec::new();
    let mut ballots = Vec::new();
    for i in 0..8 {
        people.push(person(&format!("Ana {i}"), "PS"));
        ballots.push(ballot(&format!("Ana {i}"), None, "favorable", None, "roll_call", "full_name"));
    }
    let vote = source("Aprovado", vec![bucket("aFavor", people)]);
    let verdict = compare(Some("Aprovado"), &[], &ballots, &vote);
    assert_eq!(verdict.status, "pass");
    assert_eq!(verdict.spot_checks.len(), SPOT_CHECK_LIMIT);
}

#[test]
fn person_only_under_the_official_name_resolves_for_a_full_name_key() {
    let vote = source("Aprovado", vec![bucket("aFavor", vec![person("Ana Maria Silva", "PS")])]);
    let ballots = [ballot("Ana Maria Silva", Some("Ana Silva"), "favorable", None, "recorded_divergence", "full_name")];
    let verdict = compare(Some("Aprovado"), &[], &ballots, &vote);
    assert_eq!(verdict.status, "pass", "printed-name miss falls back to the official name");
    assert_eq!(verdict.spot_checks[0].name, "Ana Silva", "the printed name is the roster short name");
}

#[test]
fn parliamentary_key_never_falls_back_to_a_different_official_name() {
    let vote = source("Aprovado", vec![bucket("contra", vec![person("AnaOTHER Silva", "PS")])]);
    let ballots = [ballot("Ana Maria Silva", Some("Ana Silva"), "favorable", None, "recorded_divergence", "parliamentary_name")];
    let verdict = compare(Some("Aprovado"), &[], &ballots, &vote);
    assert_eq!(verdict.status, "pass");
    assert!(verdict.notes.iter().any(|n| n.contains("Ana Silva")), "reported as unlisted, not guessed");
}

#[test]
fn five_value_vocabulary_is_mapped_into_stable_count_maps() {
    let vote = source("Aprovado", vec![
        bucket("aFavor", vec![person("A A", "PS"), group("PSD")]),
        bucket("contra", vec![person("B B", "PS")]),
        bucket("abstencao", vec![person("C C", "PS")]),
        bucket("ausencias", vec![group("X")]),
    ]);
    let blocks = [block("PSD", "favorable", None), block("X", "absent", None)];
    let ballots = [
        ballot("A A", None, "favorable", None, "roll_call", "full_name"),
        ballot("B B", None, "against", None, "roll_call", "full_name"),
        ballot("C C", None, "abstention", None, "roll_call", "full_name"),
        ballot("D D", None, "other", Some("n/i"), "recorded_divergence", "full_name"),
    ];
    let verdict = compare(Some("Aprovado"), &blocks, &ballots, &vote);
    assert_eq!(verdict.our_ballots["favorable"], 1);
    assert_eq!(verdict.our_ballots["against"], 1);
    assert_eq!(verdict.our_ballots["abstention"], 1);
    assert_eq!(verdict.our_ballots["other"], 1, "the fifth value survives the counts untouched");
    assert_eq!(verdict.source_blocks["aFavor"], 1);
    assert_eq!(verdict.source_people["abstencao"], 1);
}
