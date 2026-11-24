//! Fixture loading for the t6 suite: the committed carrier pairs under
//! `src/ingestion/fixtures/`, read through the public parse contract. No
//! network, no database; the XML bytes of a fixture are decoded the way the
//! fetch layer decodes a body (lossily, never fatally).

use ptrack_backend::db::ingest::DatasetRows;
use ptrack_backend::ingestion::Source;
use ptrack_backend::ingestion::parse::{Payload, Target};

pub const PAGE: &str = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx";

/// The legislature every carrier pair describes (`II` unless named `xvii`).
pub fn target(file: &str) -> Target {
    Target {
        legislature_id: if file.contains("xvii") { "XVII" } else { "II" }.to_string(),
        page_url: PAGE.to_string(),
    }
}

/// One fixture payload, with the `fich=` name a folder listing would print.
pub fn payload(source: Source, file: &str) -> Payload {
    let path = format!("{}/src/ingestion/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let fich = file.replace('_', "");
    Payload {
        source,
        url: format!("https://app.parlamento.pt/webutils/docs/doc.{}?path=FAKE-TOKEN&fich={fich}", if file.ends_with(".xml") { "xml" } else { "txt" }),
        media: if file.ends_with(".xml") { "text/xml" } else { "text/plain" }.to_string(),
        // A lossy decode is what the HTTP layer guarantees (A5 §A): bad
        // bytes become the replacement character, never a panic.
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// The `(xml, json)` pair of one legislature and one file family.
pub fn pair(source: Source, stem: &str) -> (Vec<Payload>, Vec<Payload>, Target) {
    let xml = vec![payload(source, &format!("{stem}.xml"))];
    let json = vec![payload(source, &format!("{stem}.json.txt"))];
    (xml, json, target(stem))
}

/// A stable, comparable rendering of one dataset's rows: the row structs are
/// `PartialEq`, so equality is asserted directly and this is only the
/// failure message.
pub fn shape(rows: &DatasetRows) -> String {
    match rows {
        DatasetRows::Reference(r) => format!("legislatures={} parties={}", r.legislatures.len(), r.parties.len()),
        DatasetRows::Deputies(d) => format!("deputies={} mandates={}", d.deputies.len(), d.mandates.len()),
        DatasetRows::Initiatives(i) => format!(
            "initiatives={} roll_calls={} ballots={} blocks={} events={} skipped={}",
            i.initiatives.len(),
            i.roll_calls.len(),
            i.ballots.len(),
            i.party_votes.len(),
            i.event_count(),
            i.telemetry.skipped()
        ),
    }
}

/// The deputy identity set the divergence fixtures resolve against — the
/// same rows `tests/ingestion_parsers` builds, because the pairs are the
/// same records (A4.1: the index is the only way a printed name becomes a
/// ballot, in either carrier).
pub fn index() -> ptrack_backend::ingestion::deputy_index::DeputyIndex {
    use ptrack_backend::db::ingest::DeputyIndexRow;
    use ptrack_backend::ingestion::deputy_index::DeputyIndex;
    let row = |name: &str, short: Option<&str>, acronym: &str, id: &str| DeputyIndexRow {
        legislature_id: "XVII".into(),
        name_norm: name.into(),
        short_name_norm: short.map(str::to_string),
        acronym: Some(acronym.into()),
        deputy_id: id.into(),
    };
    DeputyIndex::build(vec![
        row("maria silva", None, "PS", "950001"),
        row("joao neves", None, "PS", "950002"),
        row("rui nuno oliveira garcia da rocha", Some("rui rocha"), "IL", "950003"),
        row("pedro vaz", None, "PS", "950004"),
        row("ana costa", None, "BE", "950005"),
        row("other person", Some("ana costa"), "BE", "950006"),
    ])
}
