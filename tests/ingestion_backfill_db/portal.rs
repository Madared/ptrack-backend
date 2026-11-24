//! The portal pages discovery scrapes, as raw-cache seeds: `Cache` prefers
//! a fresh `raw_fetch` row over any HTTP request (NFR-9 read-through), so
//! the suite drives the REAL discovery chain — index → family page → folder
//! listing → export — with zero network. The export bodies are the t6
//! fixtures plus two synthetic documents (empty, truncated) this suite owns.
//! Owned by t6-ingestion-backfill.

use sqlx::PgPool;

use ptrack_backend::db;
use ptrack_backend::ingestion::cache::LISTING_PREFIX;
use ptrack_backend::ingestion::config::DEFAULT_AR_BASE_URL;

/// The open-data index `Config::default().base_url` starts discovery from.
pub const INDEX_URL: &str = DEFAULT_AR_BASE_URL;
/// The initiatives family page every folder URL resolves against.
const FAMILY_URL: &str = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx";
/// The document root every `Iniciativas<Leg>.xml` export opens with.
const ROOT: &str = "ArrayOfPt_gov_ar_objectos_iniciativas_DetalhePesquisaIniciativasOut";
/// The element name one record of that document serializes as.
const RECORD: &str = "Pt_gov_ar_objectos_iniciativas_DetalhePesquisaIniciativasOut";

/// The portal as the suite runs against it: `Constituinte` and `I` listed
/// (outside the backfill range), II and III backfillable, IV current — so
/// the range under test is exactly II→current-1.
pub const LABELS: &[&str] = &["Constituinte", "I", "II", "III", "IV"];

/// The token-bearing folder URL the family page's own anchor resolves to.
pub fn folder_url(label: &str) -> String {
    format!("{FAMILY_URL}?t=FAKE-{label}&Path={label}")
}

/// The export URL the folder listing's `.xml` anchor resolves to.
pub fn export_url(label: &str) -> String {
    format!("https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE-{label}&fich=Iniciativas{label}.xml")
}

/// The open-data index plus the initiatives family page listing `LABELS`.
pub async fn seed_portal(pool: &PgPool) {
    store(pool, &index_label(), None, INDEX_URL, INDEX_HTML).await;
    store(pool, &family_label(), None, FAMILY_URL, &family_page()).await;
}

/// One legislature's folder listing, carrying its `.xml` export link.
pub async fn seed_folder(pool: &PgPool, label: &str) {
    store(pool, &family_label(), Some(label), &folder_url(label), &folder_listing(label)).await;
}

/// One legislature's export body, cached as that family's payload.
pub async fn seed_export(pool: &PgPool, label: &str, body: &str) {
    store(pool, "iniciativas", Some(label), &export_url(label), body).await;
}

/// The real II export fixture (committed with the t6 item), decoded the way
/// the fetch layer decodes a body.
pub fn real_export() -> String {
    let path = format!("{}/src/ingestion/fixtures/iniciativas_ii.xml", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A well-formed export of the family's root that holds no record: it
/// parses to zero rows, which is AC7's subject.
pub fn empty_export() -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><{ROOT}></{ROOT}>")
}

/// A document cut off mid-record: the streamer must refuse it as a parse
/// failure, never publish the partial record it holds.
pub fn truncated_export() -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><{ROOT}><{RECORD}><IniId>777001")
}

/// A one-record export of another legislature: identity, title and the
/// session dates the FK closure needs, nothing else.
pub fn single_record_export(label: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?><{ROOT}><{RECORD}>\
         <IniNr>1</IniNr><IniTipo>F</IniTipo><IniDescTipo>Projeto de Lei</IniDescTipo>\
         <IniLeg>{label}</IniLeg><DataInicioleg>1987-11-07</DataInicioleg>\
         <IniTitulo>Medida de teste t6</IniTitulo><IniId>999001</IniId>\
         </{RECORD}></{ROOT}>"
    )
}

/// The index page: one link to the initiatives family page.
const INDEX_HTML: &str = r#"<html><body>
<a href="/Cidadania/Paginas/DAIniciativas.aspx">Iniciativas</a>
</body></html>"#;

/// The `raw_fetch.dataset` label `Cache` stores listing pages under.
fn index_label() -> String {
    format!("{LISTING_PREFIX}DadosAbertos.aspx")
}

/// The shared label of the family page and the folder listings — they
/// differ only by the legislature scope `Cache` matches exactly.
fn family_label() -> String {
    format!("{LISTING_PREFIX}DAIniciativas.aspx")
}

/// One `Pasta <label> Legislature` anchor per requested legislature.
fn family_page() -> String {
    LABELS
        .iter()
        .map(|label| {
            format!(
                r#"<a title="Pasta {label} Legislatura" href="DAIniciativas.aspx?t=FAKE-{label}&Path={label}">{label}</a>"#
            )
        })
        .collect()
}

/// One folder listing: the `.xml` export link discovery walks down to.
fn folder_listing(label: &str) -> String {
    format!(
        r#"<html><body><a title="Iniciativas{label}.xml" href="{}">export</a></body></html>"#,
        export_url(label)
    )
}

/// One seeded `raw_fetch` row, exactly as the fetch layer would store it.
async fn store(pool: &PgPool, dataset: &str, scope: Option<&str>, url: &str, body: &str) {
    db::store_raw_fetch(pool, dataset, scope, url, "text/html", body)
        .await
        .expect("seed raw cache");
}
