//! Runtime URL discovery (FR-7). The portal's `DA*.aspx` listings are scraped
//! on every run because the `path=` download tokens rotate and can never be
//! reconstructed offline. Only three literals exist: the portal page path
//! (`config`), each family's page name and its `fich=` prefix — everything
//! else is read out of the HTML just fetched.
//!
//! Listing shape, verified against the live portal on 2026-11-23: the index
//! page links `DA<Family>.aspx`; that page links
//! `<a title="Pasta XVII Legislatura" href="DA<Family>.aspx?t=<token>&Path=<token>">`;
//! that folder page links the export
//! `<a title="IniciativasXVII_json.txt" href="https://app.parlamento.pt/webutils/docs/doc.txt?path=<token>&fich=…">`.

use crate::ingestion::IngestError;
use crate::ingestion::LegislatureSelector;
use crate::ingestion::Source;
use crate::ingestion::cache::Cache;
use crate::ingestion::parse::roman_to_number;

/// One `<a …>` tag of a listing page: unescaped href and optional title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    /// `href` value, entity-unescaped, possibly still relative.
    pub href: String,
    /// `title` value when the tag carried one (the portal labels folders).
    pub title: Option<String>,
}

/// A portal folder for one legislature, as discovered in this run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Legislature label as published (`XVII`, `Constituinte`).
    pub label: String,
    /// Number parsed from the label; `0` for `Constituinte`.
    pub number: i32,
    /// Token-bearing absolute folder URL (never constructed, only scraped).
    pub url: String,
}

/// One dataset family's location for this run: folder, listing page, export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located {
    /// Legislature folder that was picked.
    pub folder: Folder,
    /// Listing page this folder was found on (record `source_url`, §5.3/§5.6).
    pub page_url: String,
    /// Export download URL with the fresh rotating token (FR-7/FR-8 key).
    pub export_url: String,
}

/// Scrape every anchor href/title. Pure: tested from committed HTML, never
/// the network.
pub fn anchors(html: &str) -> Vec<Anchor> {
    let mut found = Vec::new();
    let lower = html.to_lowercase();
    let mut at = 0usize;
    while let Some(offset) = lower[at..].find("<a ") {
        let start = at + offset;
        let Some(end) = html[start..].find('>') else { break };
        let tag = &html[start..start + end];
        if let Some(href) = attribute(tag, "href") {
            found.push(Anchor {
                href,
                title: attribute(tag, "title"),
            });
        }
        at = start + end + 1;
    }
    found
}

/// One quoted attribute of a tag, entity-unescaped (case-insensitive name).
fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let lower = tag.to_lowercase();
    let at = lower.find(&needle)? + needle.len();
    let rest = &tag[at..];
    let end = rest.find('"')?;
    Some(unescape_html(&rest[..end]))
}

/// The handful of entities these SharePoint listings emit.
pub fn unescape_html(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Resolve a possibly relative href against the page it came from.
pub fn absolutize(base: &str, href: &str) -> Result<String, IngestError> {
    let joined = reqwest::Url::parse(href)
        .or_else(|_| reqwest::Url::parse(base).and_then(|b| b.join(href)))
        .map_err(|e| IngestError::Discovery(format!("cannot resolve href {href}: {e}")))?;
    Ok(joined.into())
}

/// Legislature folders of a listing page, newest first.
pub fn folders(html: &str, base: &str) -> Result<Vec<Folder>, IngestError> {
    let mut list = Vec::new();
    for a in anchors(html) {
        let Some(label) = a.title.as_deref().and_then(folder_label_of) else {
            continue;
        };
        let number = roman_to_number(label).unwrap_or(0);
        list.push(Folder {
            label: label.to_string(),
            number,
            url: absolutize(base, &a.href)?,
        });
    }
    list.sort_by_key(|f| std::cmp::Reverse(f.number));
    Ok(list)
}

/// `Pasta XVII Legislature` → `XVII`.
fn folder_label_of(title: &str) -> Option<&str> {
    let pasta = title.strip_prefix("Pasta ")?.trim();
    let label = pasta.trim_end_matches(" Legislatura").trim();
    (!label.is_empty()).then_some(label)
}

/// Absolute URL of a family's listing page, scraped from the open-data index.
pub fn family_page_url(index_html: &str, index_url: &str, source: Source) -> Result<String, IngestError> {
    let needle = format!("/{}", source.page()).to_lowercase();
    anchors(index_html)
        .iter()
        .filter(|a| a.href.to_lowercase().ends_with(&needle))
        .map(|a| absolutize(index_url, &a.href))
        .next()
        .ok_or_else(|| {
            IngestError::Discovery(format!("no {} link on the open-data page", source.page()))
        })?
}

/// Export URL of one family inside a folder listing.
pub fn export_url(folder_html: &str, folder_url: &str, source: Source) -> Result<String, IngestError> {
    anchors(folder_html)
        .iter()
        .filter(|a| a.href.contains("docs/doc.txt") && matches_fich(&a.href, source.file_prefix()))
        .map(|a| absolutize(folder_url, &a.href))
        .next()
        .ok_or_else(|| {
            IngestError::Discovery(format!(
                "no {}_json.txt export link in the folder listing",
                source.file_prefix()
            ))
        })?
}

/// `fich=<Prefix><label>_json.txt`, and never the `.xml` sibling.
fn matches_fich(href: &str, prefix: &str) -> bool {
    let Some(fich) = href.split("fich=").nth(1) else {
        return false;
    };
    let fich = fich.split('&').next().unwrap_or(fich);
    fich.starts_with(prefix) && fich.ends_with("_json.txt")
}

/// Pick the folder this run targets: newest, or the requested number (t6).
pub fn pick_folder(found: &[Folder], wanted: LegislatureSelector) -> Result<Folder, IngestError> {
    match wanted {
        LegislatureSelector::Current => found.first().cloned().ok_or_else(|| {
            IngestError::Discovery("the portal listing shows no legislature folder".into())
        }),
        LegislatureSelector::Number(n) => found
            .iter()
            .find(|f| f.number == n)
            .cloned()
            .ok_or_else(|| IngestError::Discovery(format!("no legislature {n} folder on the portal"))),
    }
}

/// Walk the portal down to one export URL, through the polite raw cache so a
/// fresh listing is reused instead of re-scraped (NFR-9). Zero writes happen
/// here: discovery failures leave the database untouched (FR-14).
pub async fn locate(cache: &mut Cache, source: Source, wanted: LegislatureSelector) -> Result<Located, IngestError> {
    let index = cache.page(&cache.index_url(), None).await?;
    let page_url = family_page_url(&index.text, &index.url, source)?;
    let page = cache.page(&page_url, None).await?;
    let folder = pick_folder(&folders(&page.text, &page.url)?, wanted)?;
    let scope = folder.label.clone();
    let listing = cache.page(&folder.url, Some(&scope)).await?;
    let export_url = export_url(&listing.text, &listing.url, source)?;
    Ok(Located { folder, page_url, export_url })
}

