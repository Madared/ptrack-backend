//! Fixture-driven parser tests (FR-9, A3) for the current-legislature
//! Iniciativas export: bare array root, PascalCase + camelCase alias drift,
//! nested `Votacao[]`, absent/sentinel dates, an unmapped vote string, a
//! payload WITH deputy ballots and one WITHOUT them (A3.1/A3.2).
//! The reference families are covered in [`reference_cases`].

mod fixtures;
mod divergers_cases;
mod reference_cases;

use fixtures::{initiatives, parsed, Payload, PAGE};
use ptrack_backend::db::ingest::DatasetRows;
use ptrack_backend::domain::VoteKind;
use ptrack_backend::ingestion::{Dataset, IngestError, Source};
#[test]
fn bare_array_root_parses_and_keeps_the_published_trail() {
    let (rows, warnings) = parsed(Dataset::Initiatives, &initiatives("iniciativas_xvii.json.txt"));
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    assert_eq!(data.initiatives.len(), 2, "the untitled record is skipped");
    assert!(warnings.iter().any(|w| w.contains("no title")), "{warnings:?}");

    let first = &data.initiatives[0];
    assert_eq!(first.id, "900001");
    assert_eq!(first.number.as_deref(), Some("12/XVII"), "official number for ?q= (FR-30)");
    assert_eq!(first.tipo, "Projeto de Lei");
    assert_eq!(first.authors.len(), 3, "two named deputies plus the one group the AR lists");
    assert_eq!(
        first.source_url.as_deref(),
        Some("https://www.parlamento.pt/ActividadeParlamentar/Paginas/DetalheIniciativa.aspx?BID=900001"),
        "the page link the payload itself publishes"
    );
    assert_eq!(
        data.initiatives[1].source_url.as_deref(),
        Some(PAGE),
        "a record with no published page link falls back to the portal page, never a guessed one"
    );
    assert_eq!(first.events.len(), 3);
    assert_eq!(first.last_event_date.map(|d| d.to_string()).as_deref(), Some("2026-03-10"));
    assert_eq!(first.estado.as_deref(), Some("Publicação"), "the last published phase");
}

#[test]
fn casing_drift_and_nested_roll_calls_are_accepted() {
    let (rows, _) = parsed(Dataset::Initiatives, &initiatives("iniciativas_xvii.json.txt"));
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    // record 2 arrives with a lowercase `iniTitulo` and capitalized vote keys
    let drift = data.initiatives.iter().find(|i| i.id == "900002").expect("alias-drift record");
    assert!(drift.title.contains("camelCase key drift"));
    assert_eq!(drift.number.as_deref(), Some("7/XVII"));
    assert_eq!(data.roll_calls.len(), 2, "roll calls read out of IniEventos[].Votacao[]");
    let second = data.roll_calls.iter().find(|v| v.vote.id == "190002").expect("nested vote");
    assert_eq!(second.vote.vote_date.to_string(), "2026-05-08");
    assert_eq!(second.vote.result.as_deref(), Some("Rejeitado"));
    assert_eq!(second.outcome.unanimous, Some(true), "\"unanime\" stated as a word");
    assert_eq!(second.outcome.meeting.as_deref(), Some("87"));
    assert_eq!(second.outcome.meeting_type.as_deref(), Some("RP"));
    assert_eq!(second.outcome.outcome_raw.as_deref(), Some("Rejeitado"));
}

#[test]
fn absent_dates_are_null_and_never_fatal() {
    let (rows, warnings) = parsed(Dataset::Initiatives, &initiatives("iniciativas_xvii.json.txt"));
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    let sentinel = data
        .initiatives
        .iter()
        .find(|i| i.id == "900001")
        .unwrap()
        .events
        .iter()
        .find(|e| e.kind == "Publicação")
        .expect("sentinel-dated event");
    assert_eq!(sentinel.date, None, "\"—\" normalizes to NULL");
    assert!(warnings.iter().any(|w| w.contains("no title")));
}

#[test]
fn gazette_reference_is_stored_for_t6_to_join_on() {
    let (rows, _) = parsed(Dataset::Initiatives, &initiatives("iniciativas_xvii.json.txt"));
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    let voted = data.roll_calls.iter().find(|v| v.vote.id == "190001").expect("first roll call");
    assert_eq!(voted.outcome.publication.as_deref(), Some("DAR I série n.º 48 de 2026-03-10"));
    assert!(voted.vote.source_url.as_deref().unwrap().starts_with("https://debates.parlamento.pt/"));
}

#[test]
fn party_blocks_are_captured_and_no_ballot_is_invented() {
    let (rows, warnings) = parsed(Dataset::Initiatives, &initiatives("iniciativas_xvii.json.txt"));
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    assert!(data.ballots.is_empty(), "the live JSON states no deputy ballots (A3)");
    assert!(!data.party_votes.is_empty(), "party-level blocks ARE captured (A3)");
    let kind = |k: VoteKind| data.party_votes.iter().filter(|p| p.vote == k).count();
    // vote 190001: 3 a favor + 2 contra + 1 abstenção + 1 ausente group (JPP)
    // vote 190002: 2 a favor + 1 ausência
    assert_eq!(data.party_votes.len(), 10, "{:?}", data.party_votes);
    assert_eq!(kind(VoteKind::Against), 2);
    assert_eq!(kind(VoteKind::Abstention), 1);
    assert_eq!(kind(VoteKind::Absent), 2, "the ausencias list AND the `Ausência` line");
    // D1 (FR-6): the `detalhe` line labels ARE the vote vocabulary, so the
    // published family normalizes; nothing in this fixture is `other`.
    assert_eq!(kind(VoteKind::Favorable), 5, "both `A Favor` lines");
    assert_eq!(kind(VoteKind::Other), 0);
    assert!(
        data.party_votes.iter().all(|p| p.raw_vote.is_none()),
        "a mapped kind keeps no raw_vote (§4)"
    );
    assert!(data.party_votes.iter().all(|p| p.member_count.is_none()), "counts are never invented");
    assert!(
        !warnings.iter().any(|w| w.contains("unmapped AR block label")),
        "the published label family maps: {warnings:?}"
    );
}

#[test]
fn a_payload_that_states_ballots_produces_ballot_rows_only_as_stated() {
    let (rows, warnings) = parsed(Dataset::Initiatives, &initiatives("iniciativas_ballots.json.txt"));
    let DatasetRows::Initiatives(data) = rows else { panic!("wrong shape") };
    assert_eq!(data.roll_calls.len(), 1);
    assert_eq!(data.ballots.len(), 4, "the fifth ballot states no cad id: dropped, never completed");
    let kinds: Vec<&str> = data.ballots.iter().map(|v| v.vote.as_str()).collect();
    assert_eq!(kinds, ["favorable", "abstention", "against", "other"]);
    let other = data.ballots.iter().find(|v| v.vote.as_str() == "other").unwrap();
    assert_eq!(other.raw_vote.as_deref(), Some("n/i"), "unmapped value preserved verbatim");
    assert_eq!(other.deputy_id, "950004");
    assert!(data.ballots.iter().all(|v| v.roll_call_id == "190003"));
    // D1 (FR-6): the fixture's `A Favor`/`Contra` line labels now map, so the
    // only unmapped value left is the ballot's own `n/i` — reported on the
    // row (§4), never as a block-label warning.
    assert!(warnings.iter().all(|w| !w.contains("unmapped AR block label")), "{warnings:?}");
}

#[test]
fn an_empty_array_is_reported_as_a_suspicious_zero_row_result() {
    let empty = Payload {
        source: Source::Initiatives,
        url: "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=IniciativasXVII_json.txt".into(),
        media: "text/plain".into(),
        text: "[]".into(),
    };
    let (rows, _) = parsed(Dataset::Initiatives, &[empty]);
    assert!(rows.is_empty(), "the wipe guard in dataset_current refuses this live");
}

#[test]
fn an_unparsable_json_body_is_a_parse_error_not_a_panic() {
    let broken = Payload {
        source: Source::Initiatives,
        url: "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=broken".into(),
        media: "text/plain".into(),
        text: "[{\"IniId\": \"1\",}]".into(),
    };
    let err = ptrack_backend::ingestion::parse::parse(Dataset::Initiatives, &[broken], &fixtures::target(), &fixtures::index()).unwrap_err();
    assert!(matches!(err, IngestError::Parse(_)), "{err}");
}

