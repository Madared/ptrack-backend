//! A4 recorded-divergence cases: the divergence-only roll call, the full
//! nominal payload (with its divergers suppressed), the deliberately
//! malformed sample, the `member_count` capture, and the run-summary skip
//! telemetry (AC2/AC11). Fixtures carry live-portal shapes; tokens fake.

use super::fixtures::{initiatives, parsed};
use ptrack_backend::db::ingest::{DatasetRows, SkipTelemetry};
use ptrack_backend::domain::BallotSource;
use ptrack_backend::ingestion::Dataset;

fn divergers() -> DatasetRows {
    let (rows, _) = parsed(Dataset::Initiatives, &initiatives("iniciativas_divergers.json.txt"));
    rows
}

fn ballots(rows: &DatasetRows) -> Vec<(String, String, BallotSource, Option<String>)> {
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    data.ballots
        .iter()
        .map(|b| {
            (
                b.votacao_id.clone(),
                b.deputado_id.clone(),
                b.vote_source,
                b.provenance.clone(),
            )
        })
        .collect()
}

#[test]
fn named_divergers_become_recorded_divergence_ballots_with_provenance() {
    let rows = divergers();
    let got = ballots(&rows);
    // 190005: Rui Rocha (IL) under A Favor, Pedro Vaz (PS) under Contra.
    let mut named: Vec<_> = got
        .iter()
        .filter(|b| b.2 == BallotSource::RecordedDivergence)
        .collect();
    named.sort();
    assert_eq!(named.len(), 2, "the two printed individuals, the groups not");
    assert_eq!(named[0].0, "190005");
    assert_eq!(named[1].0, "190005");
    for b in &named {
        assert!(b.3.as_deref().is_some_and(|p| p.contains("under")), "{:?}", b.3);
    }
    // 950003 = rui rocha, 950004 = pedro vaz (fixture index).
    let ids: Vec<_> = named.iter().map(|b| b.1.as_str()).collect();
    assert!(ids.contains(&"950003") && ids.contains(&"950004"), "{ids:?}");
}

#[test]
fn published_counts_reach_member_count_bare_acronyms_do_not() {
    let rows = divergers();
    let DatasetRows::Initiatives(data) = &rows else { panic!("wrong shape") };
    let psd = data
        .party_votes
        .iter()
        .find(|p| p.party_acronym == "PSD" && p.roll_call_id == "190005")
        .expect("86-PSD block");
    assert_eq!(psd.member_count, Some(86), "the printed count is official data");
    let ch = data
        .party_votes
        .iter()
        .find(|p| p.party_acronym == "CH")
        .expect("bare CH block");
    assert_eq!(ch.member_count, None, "a bare acronym states no count");
    let ps_against = data
        .party_votes
        .iter()
        .find(|p| p.party_acronym == "PS" && p.roll_call_id == "190005")
        .expect("PS against block");
    assert_eq!(ps_against.member_count, None, "the block and the diverger coexist");
}

#[test]
fn full_nominal_payload_writes_roll_call_ballots_and_suppresses_divergers() {
    let rows = divergers();
    let got = ballots(&rows);
    let nominal: Vec<_> = got.iter().filter(|b| b.0 == "190006").collect();
    assert_eq!(nominal.len(), 2, "the two stated ballots");
    assert!(
        nominal.iter().all(|b| b.2 == BallotSource::RollCall),
        "DetalheVotacao rows are roll_call"
    );
    assert!(nominal.iter().all(|b| b.3.is_none()), "provenance only on divergers (AC5)");
    // Maria Silva (PS) is ALSO printed in 190006's detalhe; the A4 §6
    // no-double-count rule means she appears exactly once, as roll_call.
    assert_eq!(got.iter().filter(|b| b.1 == "950001").count(), 1);
}

#[test]
fn malformed_detalhe_is_a_warning_never_an_error_and_never_a_guessed_row() {
    let rows = divergers();
    let DatasetRows::Initiatives(data) = &rows else { panic!("wrong shape") };
    // Both malformed roll calls are still ingested.
    assert!(
        data.roll_calls.iter().any(|r| r.vote.id == "190007")
            && data.roll_calls.iter().any(|r| r.vote.id == "190008"),
        "the roll call is ingested whatever the detalhe looks like"
    );
    // 190007: bare "212" drops noise-free; the unbalanced tag leaves no items.
    // 190008: presente/preside labels skipped, mojibake and the unknown
    // person skip, the malformed paren skips, Ana Costa hits BOTH keys on
    // different people (A4.1 conflicting_name_key).
    let reasons = data.telemetry.reasons();
    assert_eq!(reasons.get(SkipTelemetry::NON_PERSON_LABEL).copied(), Some(2));
    assert_eq!(reasons.get(SkipTelemetry::UNKNOWN_DEPUTY).copied(), Some(2));
    assert_eq!(reasons.get(SkipTelemetry::PARTY_MISMATCH).copied(), None);
    assert_eq!(reasons.get(SkipTelemetry::MALFORMED_ITEM).copied(), Some(1), "the (PSD/PS) paren");
    assert_eq!(reasons.get(SkipTelemetry::CONFLICTING_NAME_KEY).copied(), Some(1), "both keys, two people");
    // No ballot was invented for 190007/190008.
    assert!(
        ballots(&rows).iter().all(|b| b.0 != "190007" && b.0 != "190008"),
        "nothing guessed from malformed lines"
    );
    assert!(!data.telemetry.is_empty());
    let lines = data.telemetry.summary_lines();
    assert!(lines.iter().all(|l| l.starts_with("divergence skipped (")), "{lines:?}");
}

#[test]
fn row_count_detail_reports_granularity_of_the_initiatives_replace() {
    let rows = divergers();
    let detail = ptrack_backend::db::ingest::row_count_detail(&rows);
    assert_eq!(detail["roll_call"], 4);
    assert_eq!(detail["ballot_roll_call"], 2);
    assert_eq!(detail["ballot_recorded_divergence"], 2);
    assert_eq!(detail["divergence_skipped"], 6);
    assert_eq!(detail["skip_reasons"]["unknown_deputy"], 2);
    assert_eq!(detail["skip_reasons"]["conflicting_name_key"], 1);
    assert_eq!(detail["resolved_by"]["full_name"], 1, "Pedro Vaz by official name");
    assert_eq!(detail["resolved_by"]["parliamentary_name"], 1, "Rui Rocha by short name");
    assert!(detail.get("party_block_vote").is_some());
}
