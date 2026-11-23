//! Fixture loading for the parser suite: committed AR payload excerpts under
//! `src/ingestion/fixtures/`, parsed through the public parse contract — no
//! network, no database (AC-1). Fixture tokens are FAKE placeholders.

use ptrack_backend::db::ingest::DatasetRows;
use ptrack_backend::ingestion::{Dataset, Source};
use ptrack_backend::ingestion::parse;

pub use ptrack_backend::ingestion::parse::{Payload, Target};

pub const PAGE: &str = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx";
pub const EXPORT: &str = "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE-TOKEN&fich=";

pub fn target() -> Target {
    Target { legislature_id: "XVII".into(), page_url: PAGE.into() }
}

pub fn payload(source: Source, file: &str) -> Payload {
    let path = format!("{}/src/ingestion/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    Payload {
        source,
        url: format!("{EXPORT}{file}"),
        media: "text/plain".into(),
        text: std::fs::read_to_string(path).expect("committed fixture"),
    }
}

pub fn parsed(dataset: Dataset, payloads: &[Payload]) -> (DatasetRows, Vec<String>) {
    parse::parse(dataset, payloads, &target(), &index()).unwrap_or_else(|e| panic!("{dataset:?}: {e}"))
}

pub fn initiatives(file: &str) -> Vec<Payload> {
    vec![payload(Source::Initiatives, file)]
}

/// The deputy identity set the divergence fixtures resolve against: the
/// names printed in `iniciativas_divergers.json.txt` (cad ids 950001+,
/// fake, like every fixture token).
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
        // The live XVII shape: `detalhe` prints the parliamentary name, the
        // official name is a different string entirely (A4.1).
        row("rui nuno oliveira garcia da rocha", Some("rui rocha"), "IL", "950003"),
        row("pedro vaz", None, "PS", "950004"),
        // A4.1 1c.3 conflict: "Ana Costa" is one person's official name and
        // another person's published parliamentary name.
        row("ana costa", None, "BE", "950005"),
        row("other person", Some("ana costa"), "BE", "950006"),
    ])
}
