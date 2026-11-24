//! Unit tests of the streaming normalizer: the wire shape it writes, the
//! encoding surprises it survives, and the failure it refuses. Pure — no
//! database, no network (AC-1).

use super::*;
use crate::ingestion::Source;
use crate::ingestion::parse_xml::field_map::FieldMap;

fn map() -> FieldMap {
    FieldMap::for_legislature(Source::Initiatives, 11)
}

fn wire(body: &str) -> String {
    normalize(body, &map()).unwrap_or_else(|e| panic!("{e}")).text
}

fn notes(body: &str) -> Vec<String> {
    normalize(body, &map()).unwrap_or_else(|e| panic!("{e}")).notes.warnings()
}

const ROOT: &str = "ArrayOfPt_gov_ar_objectos_iniciativas_DetalhePesquisaIniciativasOut";
const RECORD: &str = "Pt_gov_ar_objectos_iniciativas_DetalhePesquisaIniciativasOut";

/// One record wrapped the way the export wraps it: the root element holds
/// items named after the record TYPE, never fields directly.
fn document(fields: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><{ROOT}><{RECORD}>{fields}</{RECORD}></{ROOT}>")
}

#[test]
fn a_record_becomes_the_ar_json_wire_shape() {
    let body = document(
        "<IniId>7</IniId><IniLeg>XI</IniLeg><IniTitulo>Primeiro</IniTitulo>\
         <IniEventos><Pt_gov_ar_objectos_iniciativas_EventosOut><Fase>Entrada</Fase>\
         <DataFase>2010-09-15</DataFase></Pt_gov_ar_objectos_iniciativas_EventosOut></IniEventos>",
    );
    let text = wire(&body);
    assert_eq!(
        text,
        r#"[{"IniId":"7","IniLeg":"XI","IniTitulo":"Primeiro","IniEventos":[{"Fase":"Entrada","DataFase":"2010-09-15"}]}]"#,
        "one record, wire keys, list unwrapped from its .NET item element"
    );
    assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok(), "valid JSON: {text}");
}

#[test]
fn float_ids_are_coerced_and_dates_pass_through() {
    let body = document("<IniId>7</IniId><IniEventos><e><Votacao><v><id>47200.0</id><data>1982-05-18</data></v></Votacao></e></IniEventos>");
    let text = wire(&body);
    assert!(text.contains(r#""id":47200"#), "{text}");
    assert!(text.contains(r#""data":"1982-05-18""#), "{text}");
}

#[test]
fn empty_and_self_closed_elements_publish_nothing() {
    let text = wire(&document("<IniId></IniId><IniEpigrafe /><IniTitulo>x</IniTitulo>"));
    assert_eq!(text, r#"[{"IniId":null,"IniEpigrafe":null,"IniTitulo":"x"}]"#);
}

#[test]
fn string_lists_stay_arrays_of_strings() {
    let body = document("<IniId>7</IniId><IniEventos><e><Votacao><v><ausencias><string>PCP</string><string>PEV</string></ausencias></v></Votacao></e></IniEventos>");
    assert!(wire(&body).contains(r#""ausencias":["PCP","PEV"]"#));
}

#[test]
fn nested_namespaces_and_prefixes_are_transparent() {
    let body = format!(
        "<?xml version=\"1.0\"?><x:{ROOT} xmlns:x=\"urn:ar\"><x:{RECORD}><x:IniId>9</x:IniId></x:{RECORD}></x:{ROOT}>"
    );
    assert_eq!(wire(&body), r#"[{"IniId":"9"}]"#, "prefixed names read by their local part");
}

#[test]
fn entity_references_are_resolved_not_dropped() {
    let body = document("<IniId>7</IniId><IniTitulo>Lu&#237;s &amp; C\u{e2}mara</IniTitulo>");
    let text = wire(&body);
    assert!(text.contains("Luís & Câmara"), "{text}");
}

#[test]
fn unknown_elements_are_counted_and_pruned_noise_is_not() {
    let body = document("<IniId>7</IniId><IniNaoConhecido><a>b</a></IniNaoConhecido><IniAnexos><x><IniId>999</IniId></x></IniAnexos>");
    let text = wire(&body);
    assert_eq!(text, r#"[{"IniId":"7"}]"#, "attachment payloads never reach the wire shape");
    assert_eq!(notes(&body), vec!["xml unmapped_element[IniNaoConhecido]: 1 node(s)".to_string()]);
}

#[test]
fn crlf_line_breaks_in_a_value_become_lf_as_the_json_carrier_prints_them() {
    // Measured live on the XVII XML export: the document's own CRLF line
    // breaks reach us inside a multi-line title, while the JSON carrier of
    // the same record prints LF. XML §2.11 assigns that normalization to the
    // parser, and `&#13;` (a character reference, not a line break) stays.
    let body = document("<IniId>7</IniId><IniTitulo>a\r\nb&#13;c</IniTitulo>");
    let text = wire(&body);
    assert_eq!(text, r#"[{"IniId":"7","IniTitulo":"a\nb\rc"}]"#, "{text}");
    assert_eq!(decode("a\rb"), "a\nb", "a lone CR is a line break too");
    assert_eq!(decode("a\n"), "a\n", "an LF body is untouched");
}

#[test]
fn an_html_error_page_is_a_loud_failure() {
    let err = normalize("<html><body>erro</body></html>", &map()).unwrap_err();
    assert!(err.to_string().contains("HTML page"), "{err}");
}

#[test]
fn a_foreign_xml_root_is_not_the_family_document() {
    // Well-formed XML that is not this family's export (a sibling document
    // served under the wrong file name): the root is counted and the body
    // publishes nothing, so the run fails instead of writing an empty set.
    let err = normalize("<?xml version=\"1.0\"?><NotTheFamilyDocument><a>1</a></NotTheFamilyDocument>", &map()).unwrap_err();
    assert!(err.to_string().contains("not an XML document"), "{err}");
}

#[test]
fn a_truncated_body_fails_instead_of_publishing_half_a_legislature() {
    let body = format!("<{ROOT}><{RECORD}><IniId>7</IniId>");
    let err = normalize(&body, &map()).unwrap_err();
    assert!(err.to_string().contains("truncated xml"), "{err}");
}

#[test]
fn a_byte_order_mark_is_not_content() {
    let body = format!("\u{feff}{}", document("<IniId>7</IniId>"));
    assert_eq!(wire(&body), r#"[{"IniId":"7"}]"#);
}

#[test]
fn a_declared_non_utf8_encoding_and_bad_bytes_are_reported() {
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?><{ROOT}><{RECORD}><IniId>7</IniId>\
         <IniTitulo>Ant{}nio</IniTitulo></{RECORD}></{ROOT}>",
        '\u{fffd}'
    );
    let found = notes(&body);
    assert!(found.iter().any(|line| line.contains("declared_encoding[non-utf-8]")), "{found:?}");
    assert!(found.iter().any(|line| line.contains("undecodable_bytes[1]")), "{found:?}");
    assert!(body.contains("Ant\u{fffd}nio"), "the value is kept verbatim, never invented");
}

#[test]
fn malformed_input_never_panics() {
    // Unpaired surrogates, control characters and untervided entities all
    // have to survive as data or as an error, never as a panic (FR-9).
    // A value the fetch layer decoded lossily, an undefined entity, a
    // stray control character, an empty body and a comment-only body all
    // have to come back as data or as an error — a panic is a defect.
    let cases = [
        document("<IniId>\u{1}\u{2}</IniId>"),
        document("<IniId>&underdefined;</IniId>"),
        document("<IniId>7</IniId><IniTitulo>") + "</x>",
        String::new(),
        "<!-- only a comment -->".to_string(),
    ];
    for body in &cases {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| normalize(body, &map())));
        assert!(outcome.is_ok(), "normalize must not panic on {body:?}");
        let _ = outcome.unwrap().err();
    }
}

