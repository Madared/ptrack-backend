//! Unit tests of the shared dispatch (FR-9): the BOM-safe sniff, the
//! body-decides rule, and the loud refusal of a body that is not the
//! family's document (an HTML error page served for a rotated token).

use super::*;
use crate::db::ingest::ReferenceRows;

const EXPORT: &str = "https://app.parlamento.pt/webutils/docs/doc.txt?path=T&fich=IniciativasXVII_json.txt";
const HISTORICAL: &str = "https://app.parlamento.pt/webutils/docs/doc.xml?path=T&fich=IniciativasXI.xml";

fn target() -> Target {
    Target { legislature_id: "XVII".into(), page_url: "https://example.invalid/p".into() }
}

fn payloads(text: &str, url: &str) -> Vec<Payload> {
    vec![Payload { source: Source::Initiatives, url: url.into(), media: "text/plain".into(), text: text.into() }]
}

#[test]
fn json_roots_are_json_whatever_the_media_type_says() {
    assert_eq!(sniff("[{\"a\":1}]"), Format::Json);
    assert_eq!(sniff("\n{\"Deputados\":[]}"), Format::Json);
}

#[test]
fn tagged_bodies_are_not_json() {
    assert_eq!(sniff("<?xml version=\"1.0\"?><root/>"), Format::Xml);
    assert_eq!(sniff("<html><body>erro</body></html>"), Format::Xml);
    assert_eq!(sniff("\u{feff}<?xml version=\"1.0\"?><root/>"), Format::Xml, "the AR's XML opens with a BOM");
}

#[test]
fn the_body_decides_the_format_whichever_export_name_carried_it() {
    // The raw cache is keyed by family + legislature, so a re-run can be
    // handed either carrier of the same legislature: the body rules, and a
    // partial body (an HTML page) is never treated as JSON.
    let json_in_xml_url = Payload {
        source: Source::Initiatives,
        url: HISTORICAL.into(),
        media: "text/plain".into(),
        text: "[{\"IniId\":\"1\"}]".into(),
    };
    assert_eq!(format_of(&json_in_xml_url), Format::Json, "a cached JSON body is still JSON");
    let tagged = Payload { url: EXPORT.into(), text: "<root/>".into(), ..json_in_xml_url };
    assert_eq!(format_of(&tagged), Format::Xml, "an XML body in the JSON-named export is XML");
}

#[test]
fn a_body_that_is_not_the_family_document_fails_loudly() {
    // Measured live: a ranged or token-expired fetch answers an HTML
    // "Recurso Não Encontrado" page. The run must fail before any write
    // instead of publishing a null-filled legislature (FR-14, NFR-11).
    let err = parse(
        Dataset::Initiatives,
        &payloads("<html><body>Recurso Não Encontrado</body></html>", HISTORICAL),
        &target(),
        &DeputyIndex::default(),
    )
    .unwrap_err();
    assert!(matches!(err, IngestError::Parse(_)), "{err}");
    assert!(err.to_string().contains("HTML page"), "{err}");
}

#[test]
fn roman_folder_names_become_legislature_numbers() {
    assert_eq!(roman_to_number("XVII"), Some(17));
    assert_eq!(roman_to_number("xvii"), Some(17));
    assert_eq!(roman_to_number("XVI Legislatura"), Some(16));
    assert_eq!(roman_to_number("IV"), Some(4));
    assert_eq!(roman_to_number("XC"), Some(90));
    assert_eq!(roman_to_number("17"), Some(17));
    assert_eq!(roman_to_number("Constituinte"), None);
    assert_eq!(roman_to_number(""), None);
}

#[test]
fn empty_replaces_are_detected_before_any_write() {
    assert!(DatasetRows::Reference(ReferenceRows::default()).is_empty());
}
