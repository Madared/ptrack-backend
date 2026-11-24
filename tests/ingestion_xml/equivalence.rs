//! Carrier equivalence (t6 DoD): the SAME official records, served by the
//! AR as XML and as JSON, must produce identical `t1` row structs AND
//! identical warning sets — over II and XVII, and across a float-id record
//! and a `DD-MM-YYYY` record. This is the guard that keeps `parse_xml` a
//! normalizer instead of a second parser: any rule that drifts between the
//! two carriers fails here.

use ptrack_backend::db::ingest::DatasetRows;
use ptrack_backend::ingestion::{Dataset, Source, parse};

use super::carrier;

fn parsed(dataset: Dataset, payloads: &[ptrack_backend::ingestion::parse::Payload], target: &ptrack_backend::ingestion::parse::Target) -> (String, Vec<String>) {
    let index = ptrack_backend::ingestion::deputy_index::DeputyIndex::default();
    let (rows, warnings) = parse::parse(dataset, payloads, target, &index)
        .unwrap_or_else(|e| panic!("{dataset:?}: {e}"));
    (carrier::shape(&rows), warnings)
}

/// Asserts both carriers agree on rows and on warnings, and prints the
/// shapes when they do not.
fn assert_same_carrier(dataset: Dataset, stem: &str, source: Source) -> (String, Vec<String>) {
    let (xml, json, target) = carrier::pair(source, stem);
    let (xml_rows, xml_notes) = parsed(dataset, &xml, &target);
    let (json_rows, json_notes) = parsed(dataset, &json, &target);
    assert_eq!(xml_rows, json_rows, "{stem}: the XML carrier mapped differently from the JSON carrier");
    assert_eq!(xml_notes, json_notes, "{stem}: the XML carrier warned differently from the JSON carrier");
    (xml_rows, xml_notes)
}

#[test]
fn the_ii_initiative_pair_yields_identical_rows_and_warnings() {
    let (shape, _) = assert_same_carrier(Dataset::Initiatives, "iniciativas_ii", Source::Initiatives);
    assert!(shape.starts_with("initiatives=2 "), "{shape}");
    assert!(shape.contains("roll_calls=") && !shape.contains("roll_calls=0"), "II roll calls published: {shape}");
    assert!(shape.contains("blocks=") && !shape.contains("blocks=0"), "party blocks from the II `detalhe`: {shape}");
}

#[test]
fn the_xvii_initiative_pair_yields_identical_rows_and_warnings() {
    let (shape, _) = assert_same_carrier(Dataset::Initiatives, "iniciativas_xvii", Source::Initiatives);
    assert!(shape.starts_with("initiatives=2 "), "{shape}");
    assert!(shape.contains("roll_calls=2"), "the nested II-style roll calls survive: {shape}");
    assert!(shape.contains("blocks=10"), "party blocks from the `detalhe` HTML: {shape}");
}

/// A3.1's carrier: a payload that genuinely states deputy-level ballots must
/// publish them identically through the XML normalizer, with the same
/// `roll_call` provenance — no ballot is ever derived from a tally.
#[test]
fn a_stated_nominal_ballot_list_survives_the_xml_carrier_identically() {
    let (xml, json, t) = carrier::pair(Source::Initiatives, "iniciativas_ballots");
    let run = |payloads| {
        let (rows, warnings) = parse::parse(Dataset::Initiatives, payloads, &t, &carrier::index()).unwrap();
        let DatasetRows::Initiatives(data) = rows else { panic!("initiative rows") };
        let mut kinds: Vec<(String, String)> = data
            .ballots
            .iter()
            .map(|b| (b.deputy_id.clone(), format!("{:?}/{}", b.vote_source, b.vote.as_str())))
            .collect();
        kinds.sort();
        (kinds, warnings)
    };
    let (from_xml, xml_notes) = run(&xml);
    let (from_json, json_notes) = run(&json);
    assert!(!from_xml.is_empty(), "the stated ballots are published, not dropped");
    assert_eq!(from_xml, from_json, "one stated ballot row, same carrier semantics");
    assert_eq!(xml_notes, json_notes);
}

/// A4/A4.1's carrier: the printed divergers of a `detalhe` line resolve
/// through the identity index to the same ballots, with the same skip
/// telemetry, whichever carrier served the record.
#[test]
fn recorded_divergers_resolve_identically_through_the_xml_carrier() {
    let (xml, json, t) = carrier::pair(Source::Initiatives, "iniciativas_divergers");
    let run = |payloads| {
        let (rows, warnings) = parse::parse(Dataset::Initiatives, payloads, &t, &carrier::index()).unwrap();
        let DatasetRows::Initiatives(data) = rows else { panic!("initiative rows") };
        let mut rows_out: Vec<(String, String, String)> = data
            .ballots
            .iter()
            .map(|b| (b.deputy_id.clone(), b.vote.as_str().to_string(), b.name_key.as_str().to_string()))
            .collect();
        rows_out.sort();
        (rows_out, data.telemetry.reasons().clone(), warnings)
    };
    let (xml_ballots, xml_skips, xml_notes) = run(&xml);
    let (json_ballots, json_skips, json_notes) = run(&json);
    assert!(!xml_ballots.is_empty(), "the printed names became ballots through the index");
    assert_eq!(xml_ballots, json_ballots, "divergers identical across carriers");
    assert_eq!(xml_skips, json_skips, "skip telemetry identical across carriers");
    assert_eq!(xml_notes, json_notes, "warnings identical across carriers");
}

/// The XVII roster pair: deputies, mandates, parties and the legislature row
/// out of the XML document root (`<Legislatura>`), not a record list.
#[test]
fn the_xvii_roster_pair_publishes_the_same_deputies_and_parties() {
    let (shape, _) = assert_same_carrier(Dataset::Deputies, "informacao_base_xvii", Source::GroupInfo);
    assert!(shape.starts_with("deputies=3 mandates=3"), "{shape}");
    let (parties, _) = assert_same_carrier(Dataset::Parties, "informacao_base_xvii", Source::GroupInfo);
    assert!(parties.starts_with("legislatures=0 parties=3"), "{parties}");
}

#[test]
fn the_ii_roster_pair_publishes_the_same_deputies_and_mandates() {
    let (shape, _) = assert_same_carrier(Dataset::Deputies, "informacao_base_ii", Source::GroupInfo);
    assert!(shape.starts_with("deputies=3 mandates=3"), "{shape}");
}

#[test]
fn the_ii_roster_pair_yields_the_same_reference_rows() {
    let (shape, _) = assert_same_carrier(Dataset::Legislatures, "informacao_base_ii", Source::GroupInfo);
    assert_eq!(shape, "legislatures=1 parties=0", "only the legislature half of the pair");
}

#[test]
fn the_ii_roster_pair_yields_the_same_parties() {
    let (shape, _) = assert_same_carrier(Dataset::Parties, "informacao_base_ii", Source::GroupInfo);
    assert!(shape.starts_with("legislatures=0 parties=1"), "{shape}");
}

/// The float-id case the ruling names: the II roster spells the cad id
/// `79.0` in XML and `79` in JSON, and both must key the SAME person.
#[test]
fn a_float_id_in_xml_is_the_same_opaque_id_as_the_json_integer() {
    let (xml, json, t) = carrier::pair(Source::GroupInfo, "informacao_base_ii");
    let index = ptrack_backend::ingestion::deputy_index::DeputyIndex::default();
    let DatasetRows::Deputies(from_xml) = parse::parse(Dataset::Deputies, &xml, &t, &index).unwrap().0 else {
        panic!("deputies rows");
    };
    let DatasetRows::Deputies(from_json) = parse::parse(Dataset::Deputies, &json, &t, &index).unwrap().0 else {
        panic!("deputies rows");
    };
    let ids = |rows: &ptrack_backend::db::ingest::DeputiesRows| {
        rows.deputies.iter().map(|d| d.person.id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(ids(&from_xml), vec!["79", "3548", "3266"], "the .0 spelling never reaches an id");
    assert_eq!(ids(&from_xml), ids(&from_json), "one person, one id, whichever carrier served it");
}

/// The `DD-MM-YYYY` case: the drift fixture dates every node the old way
/// while its JSON twin uses the ISO form, and both must land on the same
/// days (FR-9 date-format drift, absorbed by the shared coercion).
#[test]
fn day_first_dates_in_xml_land_on_the_same_days_as_iso_dates_in_json() {
    let (xml, json, t) = carrier::pair(Source::Initiatives, "iniciativas_drift");
    let index = ptrack_backend::ingestion::deputy_index::DeputyIndex::default();
    let dates = |payloads| -> Vec<String> {
        let (rows, _) = parse::parse(Dataset::Initiatives, payloads, &t, &index).unwrap();
        let DatasetRows::Initiatives(data) = rows else { panic!("initiative rows") };
        let mut found: Vec<String> = data
            .roll_calls
            .iter()
            .map(|r| r.vote.vote_date.to_string())
            .chain(data.initiatives.iter().filter_map(|i| i.last_event_date.map(|d| d.to_string())))
            .collect();
        found.sort();
        found
    };
    let from_xml = dates(&xml);
    let from_json = dates(&json);
    assert!(from_xml.contains(&"2026-03-10".to_string()), "10-03-2026 parsed to the right day: {from_xml:?}");
    assert_eq!(from_xml, from_json, "the date drift is invisible to the published rows");
}

/// The drift fixture also carries a float id (`IniId` `900777.0`) and a
/// prefixed namespace: the initiative id must still be the opaque `900777`.
#[test]
fn prefixed_namespaces_and_float_ids_keep_the_opaque_identifier() {
    let (xml, json, t) = carrier::pair(Source::Initiatives, "iniciativas_drift");
    let index = ptrack_backend::ingestion::deputy_index::DeputyIndex::default();
    let ids = |payloads| -> Vec<String> {
        let (rows, _) = parse::parse(Dataset::Initiatives, payloads, &t, &index).unwrap();
        let DatasetRows::Initiatives(data) = rows else { panic!("initiative rows") };
        data.initiatives.iter().map(|i| i.id.clone()).collect()
    };
    assert_eq!(ids(&xml), vec!["900777"], "900777.0 is the id 900777, nothing else");
    assert_eq!(ids(&xml), ids(&json));
}
