//! Pure unit tests of the backfill orchestration: the II→current-1 range,
//! the `--backfill-next` flag, the out-of-range refusal and the `.xml`
//! export selection over a real (token-scrubbed) folder listing. No
//! database is connected, no request is made — the checks that need a live
//! portal are the gated suite and the documented single-legislature proof.

use super::*;
use super::export::{matches_xml_fich, xml_export_url};
use crate::db::ingest::{DatasetRows, ReferenceRows};
use crate::domain::Legislature;
use crate::ingestion::Source;
use crate::ingestion::discovery;
use crate::ingestion::cache::Cache;
use crate::ingestion::config::Config;
use crate::ingestion::discovery::Folder;

fn folder(label: &str, number: i32) -> Folder {
    Folder {
        label: label.to_string(),
        number,
        url: format!("https://example.invalid/DAIniciativas.aspx?Path={label}"),
    }
}

fn listing() -> Vec<Folder> {
    // The order the portal page prints: newest first, Constituinte last.
    vec![
        folder("XVII", 17),
        folder("XVI", 16),
        folder("XV", 15),
        folder("II", 2),
        folder("I", 1),
        folder("Constituinte", 0),
    ]
}

#[test]
fn the_backfill_range_is_ii_up_to_the_legislature_before_the_current_one() {
    let range: Vec<i32> = backfill_range(&listing()).iter().map(|f| f.number).collect();
    assert_eq!(range, vec![2, 15, 16], "oldest first, current and I/Constituinte out");
}

#[test]
fn an_empty_or_single_legislature_portal_yields_no_backfill_range() {
    assert!(backfill_range(&[]).is_empty());
    assert!(backfill_range(&[folder("XVII", 17)]).is_empty(), "nothing before the current one");
}

#[test]
fn the_backfill_next_flag_is_read_from_the_argument_list() {
    let args = |values: &[&str]| values.iter().map(|s| s.to_string()).collect::<Vec<String>>();
    assert!(next_requested(&args(&["--backfill-next", "--dataset", "iniciativas"])));
    assert!(!next_requested(&args(&["--legislatura", "16", "--dry-run"])));
    assert!(!next_requested(&args(&[])));
}

#[tokio::test]
async fn a_legislature_below_the_range_is_refused_before_any_fetch() {
    // Lazy pool: nothing connects, and the range guard must answer first.
    let pool = sqlx::PgPool::connect_lazy("postgres://127.0.0.1:1/none").expect("lazy pool");
    let mut cache = Cache::new(Config::default(), &pool).expect("cache");
    let options = Options::from_args(&[]).expect("default options");
    for number in [0, 1] {
        let found = run(&pool, &mut cache, &options, number)
            .await
            .expect_err("legislature below II is refused");
        assert!(matches!(found, IngestError::Config(_)), "{found}");
        assert!(found.to_string().contains("outside the backfill range"), "{found}");
    }
}

#[test]
fn the_xml_export_of_a_folder_listing_is_the_one_selected() {
    let html = std::fs::read_to_string(format!(
        "{}/src/ingestion/fixtures/da_iniciativas_ii_folder.html",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("committed folder listing");
    let base = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx?Path=II";
    let picked = xml_export_url(&html, base, Source::Initiatives).expect("the II folder lists an XML export");
    assert!(picked.contains("fich=IniciativasII.xml"), "{picked}");
    assert!(!picked.contains("_json.txt"), "never the JSON sibling");
    assert!(!picked.contains("Iniciativas.xsd"), "never the schema definition");
    assert!(picked.starts_with("https://app.parlamento.pt/webutils/docs/doc.xml?"), "scraped, not constructed: {picked}");
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

/// The target every orchestration test names a legislature with.
fn target() -> Target {
    Target { legislature_id: "XI".into(), page_url: "https://example.invalid/p".into() }
}

const EXPORT: &str = "https://app.parlamento.pt/webutils/docs/doc.xml?path=T&fich=IniciativasXI.xml";

#[test]
fn a_legislature_that_publishes_nothing_is_refused_before_any_write() {
    // AC7: the backfill's own zero-row refusal fires on the parsed unit, so
    // a first run against an empty database cannot call "nothing published"
    // a completed legislature (t5's wipe guard alone would let it pass).
    let empty = Prepared {
        dataset: Dataset::Initiatives,
        rows: DatasetRows::Initiatives(Default::default()),
        target: target(),
        warnings: Vec::new(),
        export_url: EXPORT.to_string(),
        files: 1,
    };
    let err = refuse_empty(&empty, 11).expect_err("zero published rows are refused");
    assert!(matches!(err, IngestError::ZeroRows(_)), "{err}");
    assert!(err.to_string().contains("legislature 11"), "{err}");

    let published = Prepared { rows: one_reference_row(), ..empty };
    assert!(refuse_empty(&published, 11).is_ok(), "one published row passes the guard");
}

/// A reference set with exactly one primary row.
fn one_reference_row() -> DatasetRows {
    DatasetRows::Reference(ReferenceRows {
        legislatures: vec![Legislature {
            id: "XI".into(),
            number: 11,
            start_date: chrono::NaiveDate::from_ymd_opt(2009, 10, 15).expect("date"),
            end_date: None,
        }],
        parties: Vec::new(),
    })
}

#[test]
fn only_an_explicit_legislature_or_the_flag_reaches_the_backfill_path() {
    // FR-31: the current-legislature path stays the default; the historical
    // path is entered only by name (`--legislatura <n>`, roman or number) or
    // by `--backfill-next` (which ignores the selector and queries instead).
    assert!(!historical_requested(&args(&[]), &Options::from_args(&args(&[])).expect("defaults")));
    let numbered = Options::from_args(&args(&["--legislatura", "16"])).expect("number");
    assert!(historical_requested(&args(&[]), &numbered), "--legislatura is a backfill run");
    let next_only = Options::from_args(&args(&["--backfill-next"])).expect("flag");
    assert!(
        historical_requested(&args(&["--backfill-next"]), &next_only),
        "the flag alone routes even though the selector stays Current"
    );
    assert!(next_requested(&args(&["--dataset", "all", "--backfill-next"])), "the flag survives --dataset");
}

#[test]
fn the_xml_sibling_is_preferred_over_the_json_sibling_of_the_same_folder() {
    // The XVII folder page (t5's committed listing) prints BOTH carriers —
    // measured across II→XVII — so the picker must take the XML one.
    let html = std::fs::read_to_string(format!(
        "{}/src/ingestion/fixtures/da_iniciativas_xvii_folder.html",
        env!("CARGO_MANIFEST_DIR")
    ))
    .expect("committed folder listing");
    let base = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx?Path=XVII";
    let picked = xml_export_url(&html, base, Source::Initiatives).expect("the XVII folder lists an XML export");
    assert!(picked.contains("fich=IniciativasXVII.xml"), "{picked}");
    assert!(!picked.contains("_json.txt"), "the JSON sibling is not the historical carrier");
    // …and t5's JSON picker still finds its own carrier on the same page.
    let json = discovery::export_url(&html, base, Source::Initiatives).expect("the JSON export");
    assert!(json.contains("fich=IniciativasXVII_json.txt"), "{json}");
}

#[test]
fn fich_matching_is_by_family_prefix_and_xml_suffix_only() {
    assert!(matches_xml_fich("x?fich=IniciativasXVI.xml&Inline=true", "Iniciativas"));
    assert!(matches_xml_fich("x?fich=InformacaoBaseII.xml", "InformacaoBase"));
    assert!(!matches_xml_fich("x?fich=IniciativasII_json.txt", "Iniciativas"));
    assert!(!matches_xml_fich("x?fich=Iniciativas.xsd", "Iniciativas"));
    assert!(!matches_xml_fich("x?fich=RegistoBiograficoII.xml", "Iniciativas"));
}
