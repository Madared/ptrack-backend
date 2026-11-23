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
    Target { legislatura_id: "XVII".into(), page_url: PAGE.into() }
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
    parse::parse(dataset, payloads, &target()).unwrap_or_else(|e| panic!("{dataset:?}: {e}"))
}

pub fn initiatives(file: &str) -> Vec<Payload> {
    vec![payload(Source::Iniciativas, file)]
}
