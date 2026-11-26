//! Unit tests for the recorded-divergence extraction (A4 §1): every
//! item shape, skip reason and the two suppression rules, driven from
//! printed text and a fixture deputy index — no IO.

use super::*;
use crate::db::ingest::DeputyIndexRow;
use crate::ingestion::parse_json::vote::blocks::classify;

fn index() -> DeputyIndex {
    DeputyIndex::build(vec![
        DeputyIndexRow {
            legislature_id: "XVII".into(),
            name_norm: "maria silva".into(),
            short_name_norm: None,
            acronym: Some("PS".into()),
            deputy_id: "101".into(),
        },
        DeputyIndexRow {
            legislature_id: "XVII".into(),
            name_norm: "rui nuno oliveira garcia da rocha".into(),
            short_name_norm: Some("rui rocha".into()),
            acronym: Some("IL".into()),
            deputy_id: "102".into(),
        },
    ])
}

fn run(detail: &str) -> InitiativeRows {
    let mut rows = InitiativeRows::default();
    let text = Some(detail.to_string());
    diverger_rows("7", "XVII", &classify(&text), &index(), false, &mut rows);
    rows
}

#[test]
fn named_individuals_become_recorded_divergence_ballots() {
    let rows = run("Contra: 86-PSD, Maria Silva (PS)");
    assert_eq!(rows.ballots.len(), 1, "the named person, not the group");
    let ballot = &rows.ballots[0];
    assert_eq!(ballot.vote_source, BallotSource::RecordedDivergence);
    assert_eq!(ballot.vote, VoteKind::Against);
    assert_eq!(ballot.provenance.as_deref(), Some("Maria Silva (PS) under \"Contra\""));
    assert_eq!(ballot.party_acronym.as_deref(), Some("PS"));
    assert_eq!(ballot.roll_call_id, "7");
}

#[test]
fn group_lines_never_produce_ballots() {
    assert!(run("A Favor: 86-PSD, 12-PS, IL").ballots.is_empty());
}

#[test]
fn a_favor_and_ausencia_line_labels_map_like_the_rest_of_the_family() {
    // FR-6 defect D1: a diverger printed under `A Favor` is a favorable
    // ballot, under `Ausência` an absent one — the line-label family shares
    // the single mapping table, so neither keeps a raw_vote (§4).
    let rows = run("A Favor: Maria Silva (PS)");
    assert_eq!(rows.ballots[0].vote, VoteKind::Favorable);
    assert_eq!(rows.ballots[0].raw_vote, None);
    assert_eq!(
        rows.ballots[0].provenance.as_deref(),
        Some("Maria Silva (PS) under \"A Favor\""),
        "the printed label stays verbatim in the provenance"
    );
    let absent = run("Ausência: Maria Silva (PS)");
    assert_eq!(absent.ballots[0].vote, VoteKind::Absent);
    assert_eq!(absent.ballots[0].raw_vote, None);
}

#[test]
fn unmapped_label_is_other_with_the_label_verbatim_never_favorable() {
    let rows = run("Votos favoraveis: Maria Silva (PS)");
    let ballot = &rows.ballots[0];
    assert_eq!(ballot.vote, VoteKind::Other);
    assert_eq!(ballot.raw_vote.as_deref(), Some("Votos favoraveis"));
}

#[test]
fn skip_reasons_are_counted_per_shape() {
    let rows = run("Maria Silva (PS)\nContra: (PSD/PS), Pedro Pintor (Nowhere), Rui Rocha (PS)");
    let reasons = rows.telemetry.reasons();
    assert_eq!(reasons.get(SkipTelemetry::NO_LABEL_CONTEXT).copied(), Some(1));
    assert_eq!(reasons.get(SkipTelemetry::MALFORMED_ITEM).copied(), Some(1));
    assert_eq!(reasons.get(SkipTelemetry::UNKNOWN_DEPUTY).copied(), Some(1));
    assert_eq!(reasons.get(SkipTelemetry::PARTY_MISMATCH).copied(), Some(1));
    assert!(rows.ballots.is_empty(), "nothing is guessed");
}

#[test]
fn a_name_printed_twice_with_two_states_skips_every_occurrence() {
    let rows = run("Contra: Maria Silva (PS)\nA Favor: Maria Silva (PS)");
    assert!(rows.ballots.is_empty(), "never last-write-wins");
    assert_eq!(
        rows.telemetry.reasons().get(SkipTelemetry::DUPLICATE_NAME).copied(),
        Some(2)
    );
}

#[test]
fn chair_labels_are_non_person_and_nominal_lists_suppress_divergers() {
    let rows = run("Preside: Maria Silva (PS)");
    assert!(rows.ballots.is_empty());
    assert_eq!(
        rows.telemetry.reasons().get(SkipTelemetry::NON_PERSON_LABEL).copied(),
        Some(1)
    );
    let mut base = InitiativeRows::default();
    let text = Some("Contra: Maria Silva (PS)".to_string());
    diverger_rows("7", "XVII", &classify(&text), &index(), true, &mut base);
    assert!(base.ballots.is_empty(), "A4 §6: no double-count in one event");
}

#[test]
fn mojibake_names_never_panic_and_never_resolve() {
    let rows = run("Contra: JosÃ© Silva (PS), Maria Silva (PS)");
    assert_eq!(rows.ballots.len(), 1, "only the clean printed name states");
    assert_eq!(
        rows.telemetry.reasons().get(SkipTelemetry::UNKNOWN_DEPUTY).copied(),
        Some(1)
    );
}
