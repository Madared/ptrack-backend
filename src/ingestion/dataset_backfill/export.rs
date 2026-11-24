//! The carrier lookup of a backfill run (FR-7, FR-9): the family's listing
//! page, the target legislature's folder, and which export of that folder is
//! read — the `.xml` one when the portal lists it, else its `_json.txt`
//! sibling. Every URL here is scraped from the page just fetched; none is
//! ever constructed (FR-7), and every fetch goes through t5's polite raw
//! cache (FR-8, NFR-9).
//!
//! Split out of `dataset_backfill` as the module-directory pattern the
//! project already uses (`deputy_index/tests.rs`); the public path stays
//! `ingestion::dataset_backfill::*`.

use crate::ingestion::IngestError;
use crate::ingestion::LegislatureSelector;
use crate::ingestion::Source;
use crate::ingestion::cache::Cache;
use crate::ingestion::discovery::{self, Folder, Located};

/// The legislature folders of the initiatives page, scraped (FR-7).
pub(super) async fn portal_legislatures(cache: &mut Cache) -> Result<Vec<Folder>, IngestError> {
    let page_url = family_page(cache, Source::Initiatives).await?;
    let page = cache.page(&page_url, None).await?;
    discovery::folders(&page.text, &page.url)
}

/// The listing page of one family, scraped from the open-data index.
pub(super) async fn family_page(cache: &mut Cache, source: Source) -> Result<String, IngestError> {
    let index = cache.page(&cache.index_url(), None).await?;
    discovery::family_page_url(&index.text, &index.url, source)
}

/// Walk one family to its export for the target legislature: the XML one when
/// the folder lists it, else the JSON export (`parse::parse` dispatches
/// whichever body arrives).
pub(super) async fn locate(cache: &mut Cache, source: Source, wanted: LegislatureSelector) -> Result<Located, IngestError> {
    let page_url = family_page(cache, source).await?;
    let page = cache.page(&page_url, None).await?;
    let folder = discovery::pick_folder(&discovery::folders(&page.text, &page.url)?, wanted)?;
    let scope = folder.label.clone();
    let listing = cache.page(&folder.url, Some(&scope)).await?;
    let export_url = xml_export_url(&listing.text, &listing.url, source)
        .or(discovery::export_url(&listing.text, &listing.url, source).ok())
        .ok_or_else(|| {
            IngestError::Discovery(format!("the {} folder lists no {} export", folder.label, source.file_prefix()))
        })?;
    Ok(Located { folder, page_url, export_url })
}

/// The `.xml` export link of a folder listing, matched on the discovered
/// `fich=` name (FR-7: nothing is constructed).
pub fn xml_export_url(html: &str, base: &str, source: Source) -> Option<String> {
    discovery::anchors(html)
        .iter()
        .filter(|anchor| anchor.href.contains("docs/doc."))
        .filter(|anchor| matches_xml_fich(&anchor.href, source.file_prefix()))
        .find_map(|anchor| discovery::absolutize(base, &anchor.href).ok())
}

/// True for `fich=<Prefix><label>.xml` — never the JSON sibling nor the
/// `.xsd`/`.pdf` definitions.
pub fn matches_xml_fich(href: &str, prefix: &str) -> bool {
    let Some(fich) = href.split("fich=").nth(1) else {
        return false;
    };
    let fich = fich.split('&').next().unwrap_or(fich).to_lowercase();
    fich.starts_with(&prefix.to_lowercase()) && fich.ends_with(".xml")
}
