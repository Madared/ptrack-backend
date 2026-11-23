//! Fixture-driven discovery tests (FR-7): the portal listing structure is
//! read from committed HTML excerpts — never the network — and the tokens in
//! them are FAKE placeholders (NFR-12: no real token or credential is ever
//! committed).

use ptrack_backend::ingestion::discovery::{
    anchors, export_url, folders, pick_folder, unescape_html,
};
use ptrack_backend::ingestion::{IngestError, LegislatureSelector, Source};

fn html(name: &str) -> String {
    let path = format!("{}/src/ingestion/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path).expect("committed fixture")
}

const FAMILY_PAGE: &str = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx";

#[test]
fn the_open_data_index_exposes_every_family_page() {
    let index = html("da_index_page.html");
    for name in ["DAIniciativas.aspx", "DAInformacaoBase.aspx", "DARegistoBiografico.aspx"] {
        assert!(
            anchors(&index).iter().any(|a| a.href.ends_with(&format!("/{name}"))),
            "{name} missing from the index page"
        );
    }
    // entity-unescaped hrefs are usable as-is
    assert_eq!(unescape_html("a&amp;b"), "a&b");
}

#[test]
fn folder_titles_become_numbered_folders_newest_first() {
    let found = folders(&html("da_folder_listing.html"), FAMILY_PAGE).unwrap();
    assert_eq!(
        found.iter().map(|f| f.sigla.as_str()).collect::<Vec<_>>(),
        ["XVII", "XVI", "Constituinte"]
    );
    assert_eq!(found[0].number, 17);
    assert_eq!(found[2].number, 0, "Constituinte has no roman number");
    assert!(
        found[0].url.contains("Path=FAKE-TOKEN-FOR-TESTS"),
        "the scraped token is copied verbatim, never assembled (FR-7)"
    );
}

#[test]
fn the_selector_decides_the_folder_and_a_missing_one_is_a_discovery_error() {
    let found = folders(&html("da_folder_listing.html"), FAMILY_PAGE).unwrap();
    assert_eq!(pick_folder(&found, LegislatureSelector::Current).unwrap().sigla, "XVII");
    assert_eq!(pick_folder(&found, LegislatureSelector::Number(16)).unwrap().sigla, "XVI");
    assert!(matches!(
        pick_folder(&found, LegislatureSelector::Number(1)),
        Err(IngestError::Discovery(_))
    ));
}

#[test]
fn the_json_export_link_is_taken_and_the_xml_sibling_is_left_to_t6() {
    let folder = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx?Path=FAKE";
    let url = export_url(&html("da_iniciativas_xvii_folder.html"), folder, Source::Iniciativas).unwrap();
    assert!(url.contains("fich=IniciativasXVII_json.txt"));
    assert!(url.contains("path=FAKE-TOKEN-FOR-TESTS"));
    assert!(!url.contains(".xml"));
}

#[test]
fn a_folder_without_the_family_export_fails_discovery() {
    let html = html("da_iniciativas_xvii_folder.html");
    let other = "https://www.parlamento.pt/Cidadania/Paginas/DAInformacaoBase.aspx?Path=FAKE";
    assert!(matches!(
        export_url(&html, other, Source::InformacaoBase),
        Err(IngestError::Discovery(_))
    ));
}

#[test]
fn relative_and_absolute_hrefs_both_resolve() {
    use ptrack_backend::ingestion::discovery::absolutize;
    assert_eq!(
        absolutize("https://x.invalid/a/page.aspx", "/c/d.html").unwrap(),
        "https://x.invalid/c/d.html"
    );
    assert_eq!(
        absolutize("https://x.invalid/a/page.aspx", "https://y.invalid/z").unwrap(),
        "https://y.invalid/z"
    );
    assert!(matches!(absolutize("not a url", "nor this"), Err(IngestError::Discovery(_))));
}

#[test]
fn the_index_page_link_is_matched_case_insensitively() {
    use ptrack_backend::ingestion::discovery::family_page_url;
    let index = html("da_index_page.html");
    let base = "https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx";
    let pages = "https://www.parlamento.pt/Cidadania/Paginas";
    for (source, page) in [
        (Source::Iniciativas, "DAIniciativas.aspx"),
        (Source::InformacaoBase, "DAInformacaoBase.aspx"),
        (Source::RegistoBiografico, "DARegistoBiografico.aspx"),
    ] {
        let url = family_page_url(&index, base, source).unwrap_or_else(|e| panic!("{page}: {e}"));
        assert_eq!(url, format!("{pages}/{page}"), "resolved against the portal page it came from");
    }
    let empty = "<html></html>";
    assert!(matches!(
        family_page_url(empty, base, Source::Iniciativas),
        Err(IngestError::Discovery(_))
    ));
}
