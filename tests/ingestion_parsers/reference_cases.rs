//! Fixture-driven tests for the reference families (FR-9): InformacaoBase →
//! `legislatura`/`partido`, and the deputies roster InformacaoBase and
//! RegistoBiografico must agree on (who held a seat, party at mandate time,
//! constituency, sentinel values, foreign-key closure).

use ptrack_backend::db::ingest::DatasetRows;
use ptrack_backend::ingestion::{Dataset, Source};
use ptrack_backend::ingestion::parse::Payload;

use super::fixtures::{PAGE, parsed, payload};

#[test]
fn reference_rows_come_from_informacao_base() {
    let base = vec![payload(Source::GroupInfo, "informacao_base_xvii.json.txt")];
    let (rows, _) = parsed(Dataset::Legislatures, &base);
    let DatasetRows::Reference(legislatures) = rows else { panic!("wrong shape") };
    assert_eq!(legislatures.legislatures.len(), 1);
    let xvii = &legislatures.legislatures[0];
    assert_eq!(xvii.id, "XVII", "the roman label is the identifier every family carries");
    assert_eq!(xvii.number, 17);
    assert_eq!(xvii.start_date.to_string(), "2025-06-03");
    assert_eq!(xvii.end_date, None, "an open legislature states no end date");

    let (rows, _) = parsed(Dataset::Parties, &base);
    let DatasetRows::Reference(parties) = rows else { panic!("wrong shape") };
    assert_eq!(parties.parties.len(), 3);
    let cds = parties.parties.iter().find(|p| p.acronym == "CDS-PP").expect("party");
    assert_eq!(cds.id, "cds-pp", "id = lowercase acronym (schema rule)");
    assert_eq!(cds.name, "Centro Democrático Social - Partido Popular");
}

#[test]
fn deputies_are_filtered_to_the_stated_seat_and_joined_with_the_registry() {
    let payloads = vec![
        payload(Source::GroupInfo, "informacao_base_xvii.json.txt"),
        payload(Source::BioRegistry, "registo_biografico_xvii.json.txt"),
    ];
    let (rows, warnings) = parsed(Dataset::Deputies, &payloads);
    let DatasetRows::Deputies(data) = rows else { panic!("wrong shape") };
    let ids: Vec<&str> = data.deputies.iter().map(|d| d.person.id.as_str()).collect();
    // 950001 Efetivo, 950002 Efetivo Temporário, 950003 Suplente but the
    // registry lists a XVII biography, 950004 Efetivo Definitivo (MISTO),
    // 950008 registry-only addition. Skipped: 950005 no name, 950006 another
    // legislature, 950007 registry with no legislature entry.
    assert_eq!(ids, ["950001", "950002", "950003", "950004", "950008"]);
    assert_eq!(data.mandates.len(), 5);
    assert_skip_warnings(&warnings);
    assert_mandate_details(&data);
    assert_eq!(data.closure.legislatures.len(), 1, "mandate FK is satisfied by the closure");
}

/// The three skip classes the roster must report (never drop silently).
fn assert_skip_warnings(warnings: &[String]) {
    assert!(warnings.iter().any(|w| w.contains("without a name")), "{warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("another legislature")));
    assert!(warnings.iter().any(|w| w.contains("outside GruposParlamentares")));
}

/// Per-deputy mandate facts, each stating the published rule it proves.
fn assert_mandate_details(data: &ptrack_backend::db::ingest::DeputiesRows) {
    let lisbon = data.mandates.iter().find(|m| m.deputado_id == "950001").unwrap();
    assert_eq!(lisbon.constituency.as_deref(), Some("Lisboa"));
    assert_eq!(lisbon.party.as_ref().unwrap().id, "ps");
    assert_eq!(lisbon.legislatura_id, "XVII");
    // latest affiliation wins for the person whose group entry was renewed
    let switcher = data.mandates.iter().find(|m| m.deputado_id == "950002").unwrap();
    assert_eq!(switcher.party.as_ref().unwrap().acronym, "PSD");
    // the sentinel circle normalizes to NULL, never to "—"
    let no_circle = data.mandates.iter().find(|m| m.deputado_id == "950003").unwrap();
    assert_eq!(no_circle.constituency, None);
    // a group outside GruposParlamentares keeps the mandate and joins the closure
    let mixed = data.mandates.iter().find(|m| m.deputado_id == "950004").unwrap();
    assert_eq!(mixed.party.as_ref().unwrap().id, "misto");
    assert!(data.closure.parties.iter().any(|p| p.id == "misto"));
}

#[test]
fn an_html_error_page_is_a_parse_error_not_a_panic() {
    let bad = Payload {
        source: Source::Initiatives,
        url: format!("{PAGE}?err"),
        media: "text/plain".into(),
        text: "<html><body>RequestError</body></html>".into(),
    };
    let err = parse(Dataset::Initiatives, &[bad]).unwrap_err();
    assert!(matches!(err, ptrack_backend::ingestion::IngestError::Parse(_)), "{err}");
}

/// Direct call to the parse contract, keeping the error (unlike `parsed`).
fn parse(dataset: Dataset, payloads: &[Payload]) -> Result<(DatasetRows, Vec<String>), ptrack_backend::ingestion::IngestError> {
    use ptrack_backend::ingestion::parse::parse as parse_contract;
    parse_contract(dataset, payloads, &super::fixtures::target(), &super::fixtures::index())
}
