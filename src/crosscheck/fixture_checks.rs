//! Offline fixture→compare checks (FR-28 AC1/AC4 at the pure layer): the
//! committed source responses are compared against the our-side rows the
//! fixtures prove exist, including the seeded-error shape (one flipped state
//! must surface as a finding, not crash or pass) and the CLI exit-code table.

use super::compare::compare;
use super::report::CheckReport;
use super::sources::{parse_vote, SourceVote};
use super::{Options, Target, exit_code, CheckError};
use crate::db::quality::{BallotRow, GroupBlock};
use chrono::Utc;

fn fixture(name: &str) -> SourceVote {
    let raw = std::fs::read_to_string(format!(
        concat!(env!("CARGO_MANIFEST_DIR"), "/src/crosscheck/fixtures/{}"), name))
        .expect("committed fixture");
    parse_vote("https://api.openar.pt/v1/votacoes/x", &serde_json::from_str(&raw).unwrap())
        .expect("parses")
        .expect("covered")
}

fn block(acronym: &str, vote: &str) -> GroupBlock {
    GroupBlock { party_acronym: acronym.into(), vote: vote.into(), raw_vote: None, member_count: None }
}

fn ballot(name: &str, vote: &str) -> BallotRow {
    BallotRow { deputy_id: name.into(), name: name.into(), short_name: None,
        party_acronym: Some("PS".into()), vote: vote.into(), raw_vote: None,
        ballot_kind: "recorded_divergence".into(), name_key: "full_name".into() }
}

fn report(status: &str) -> CheckReport {
    CheckReport {
        legislature_id: "X".into(), roll_call_id: "1".into(), initiative_id: "2".into(),
        status: status.into(), source_name: "openar.pt".into(), source_url: "u".into(),
        ar_source_url: "a".into(), our_summary: serde_json::json!({}),
        discrepancies: Vec::new(), notes: Vec::new(), checked_at: Utc::now(), cached: false,
    }
}

#[test]
fn the_xvii_fixture_matches_the_record_it_was_captured_against() {
    let vote = fixture("openar_vote_xvii_named.json");
    let blocks = ["PSD", "CH", "IL", "L", "CDS-PP", "BE", "PAN", "JPP"]
        .iter().map(|a| block(a, "favorable")).collect::<Vec<_>>();
    let ballots = ["Pedro Nuno Santos", "Sandra Lopes", "Aida Carvalho"]
        .iter().map(|n| ballot(n, "favorable")).collect::<Vec<_>>();
    // The fixture abstains PCP (and PS as a block); claiming PCP favorable
    // must surface as exactly one group finding — `12-PS` genuinely voted
    // A Favor in the source, so PS itself agrees.
    let wrong = [block("PCP", "favorable")];
    let verdict = compare(Some("Aprovado"), &[blocks[..].to_vec(), wrong.to_vec()].concat(), &ballots, &vote);
    assert_eq!(verdict.status, "mismatch");
    let found = verdict.discrepancies.iter().map(|d| d.subject.clone()).collect::<Vec<_>>();
    assert_eq!(found, vec!["PCP".to_string()]);
}

#[test]
fn a_single_flipped_ballot_state_is_detected_with_its_identity() {
    let vote = fixture("openar_vote_xvi_named.json");
    let ballots = [ballot("Luís Dias", "favorable")]; // the fixture records him Contra
    let verdict = compare(Some("Rejeitado"), &[], &ballots, &vote);
    assert_eq!(verdict.status, "mismatch");
    let finding = verdict.discrepancies.iter().find(|d| d.kind == "ballot").expect("ballot finding");
    assert_eq!(finding.subject, "Luís Dias");
    assert_eq!(finding.theirs, "contra");
}

#[test]
fn the_group_only_fixture_never_reports_missing_individuals_as_failures() {
    let vote = fixture("openar_vote_ii_group.json");
    let blocks = [block("PCP", "favorable"), block("PSD", "against"), block("PS", "abstention"), block("UDP", "absent")];
    let verdict = compare(Some("Rejeitado"), &blocks, &[], &vote);
    assert_eq!(verdict.status, "pass");
    assert!(verdict.discrepancies.is_empty());
}

#[test]
fn exit_codes_follow_the_documented_table() {
    assert_eq!(exit_code(&[report("pass"), report("not_covered")], None), 0);
    assert_eq!(exit_code(&[report("pass"), report("mismatch")], None), 1);
    assert_eq!(exit_code(&[report("no_data")], None), 1);
    assert_eq!(exit_code(&[report("source_unavailable")], None), 2);
    assert_eq!(exit_code(&[], Some(&CheckError::Config("x".into()))), 2);
}

#[test]
fn the_json_flag_is_transport_only_and_leaves_the_scope_parse_alone() {
    // `--json` must not change what is checked: same scope, same force as
    // without it (the transport decides rendering, not the crosscheck).
    let with = Options::from_args(&["--all".into(), "--json".into()]).unwrap();
    let without = Options::from_args(&["--all".into()]).unwrap();
    assert_eq!(with, without, "--json is invisible to Options parsing");
    assert_eq!(with.target, Target::All);
}
