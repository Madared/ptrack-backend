//! The value rules of the historical wire shape (FR-9): how one XML leaf
//! becomes one JSON value, how entity references and encoding surprises are
//! handled, and the body-level refusals — what happens to a payload that is
//! not the family document at all.
//!
//! Split out of `wire` under the nested-split rule the t6 ruling
//! pre-approves inside `parse_xml/`.

use crate::ingestion::IngestError;
use crate::ingestion::parse_xml::field_map::FieldMap;
use crate::ingestion::parse_xml::notes::Notes;

/// The JSON of a leaf: `null` where the AR states nothing, the integer an
/// id's float spelling denotes, else the verbatim string.
pub fn leaf_value(numeric: bool, text: &str) -> String {
    let value = text.trim();
    if value.is_empty() {
        return "null".to_string();
    }
    if numeric && let Some(int) = integral(value) {
        return int;
    }
    quote(value)
}

/// `79.0` and `3230.00` are the ids `79` and `3230`; anything else is not.
fn integral(value: &str) -> Option<String> {
    let (head, tail) = value.split_once('.')?;
    if head.is_empty() || !head.bytes().all(|byte| byte.is_ascii_digit()) || tail.is_empty() {
        return None;
    }
    tail.bytes().all(|byte| byte == b'0').then(|| head.to_string())
}

/// One JSON string, escaped by serde — never hand-rolled.
pub fn quote(value: &str) -> String {
    serde_json::Value::String(value.to_string()).to_string()
}

/// Text content with its entity references resolved; an undecodable run is
/// the AR's own bytes and is kept verbatim, never dropped (FR-9). Line
/// endings are normalized FIRST, because XML §2.11 makes them the parser's
/// job — see [`line_endings`].
pub fn decode(raw: &str) -> String {
    let text = line_endings(raw);
    quick_xml::escape::unescape(&text)
        .map(|cow| cow.into_owned())
        .unwrap_or_else(|_| text)
}

/// XML 1.0 §2.11 (Normalized Information): every line break in the source
/// document — `LF`, `CR` or `CRLF` — reaches the application as `#xA`. The
/// AR writes its XML exports with CRLF endings, so a multi-line title
/// arrives as `...\r\n...` where the JSON carrier of the same record prints
/// `\n`: normalizing here is what makes the two carriers equivalent, and it
/// is the spec's rule, not an invention (a `&#13;` character reference is
/// NOT a line break and stays verbatim, because this runs on the raw event
/// text before unescaping).
fn line_endings(raw: &str) -> String {
    if !raw.contains('\r') {
        return raw.to_string();
    }
    raw.replace("\r\n", "\n").replace('\r', "\n")
}

/// A standalone general reference (`&lt;`, `&#45;`) as its own text.
pub fn entity(reference: &str) -> Option<String> {
    if let Some(text) = quick_xml::escape::resolve_predefined_entity(reference) {
        return Some(text.to_string());
    }
    let digits = reference.strip_prefix('#')?;
    let code = char_code(digits)?;
    char::from_u32(code).map(|character| character.to_string())
}

/// Decimal or hexadecimal character reference value.
fn char_code(digits: &str) -> Option<u32> {
    match digits.strip_prefix(['x', 'X']) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => digits.parse::<u32>().ok(),
    }
}

/// Encoding normalization before parsing (FR-9): the byte-order mark is
/// dropped and the two surprises the historical exports actually carry are
/// counted — a prolog declaring a non-UTF-8 encoding, and the replacement
/// characters the fetch layer substituted for bytes that were not valid
/// UTF-8. Decoding belongs to `fetch` (its `charset` feature, A5 §A): the
/// body reaches this module as text, so a byte-level re-decode is not t6's
/// to invent. Both cases are reported, never guessed, never fatal.
pub fn declare(body: &str, notes: &mut Notes) -> String {
    let stripped = trim_bom(body);
    let head = head_of(stripped, PROLOG_WINDOW).to_lowercase();
    if NON_UTF8.iter().any(|label| head.contains(label)) {
        notes.skip("declared_encoding[non-utf-8]");
    }
    let replaced = stripped.matches(REPLACEMENT).count();
    if replaced > 0 {
        notes.skip(&format!("undecodable_bytes[{replaced}]"));
    }
    stripped.to_string()
}

/// The first `window` bytes of a body, cut at a character boundary: the
/// prefix that carries the prolog or the page's opening tags. Slicing by
/// byte count alone would panic on an accent that straddles the window.
fn head_of(body: &str, window: usize) -> &str {
    &body[..body.floor_char_boundary(body.len().min(window))]
}

/// Bytes scanned for the prolog and the HTML interstitial.
const PROLOG_WINDOW: usize = 200;

/// Encodings the AR has served for these exports besides UTF-8.
const NON_UTF8: &[&str] = &["iso-8859-1", "iso-8859-9", "windows-1252", "latin"];

/// The substitution character a lossy decode leaves behind.
const REPLACEMENT: char = '\u{fffd}';

/// Byte-order marks are not XML content and quick-xml keeps them.
fn trim_bom(body: &str) -> &str {
    body.strip_prefix('\u{feff}').unwrap_or(body)
}

/// True for the portal's HTML interstitial, served with HTTP 200 when a
/// download token has rotated between discovery and fetch (measured live on
/// the XVI backfill): the body is a page, not the export.
pub fn is_html_page(body: &str) -> bool {
    let head = head_of(body, HTML_WINDOW).to_lowercase();
    head.contains("<!doctype html") || head.contains("<html")
}

/// Bytes scanned for the interstitial's opening tags.
const HTML_WINDOW: usize = 400;

/// The actionable failure of a rotated token: re-discover, never guess, and
/// no URL is printed because its token is credential-like (NFR-12).
pub fn html_page(map: &FieldMap) -> IngestError {
    IngestError::Parse(format!(
        "the AR {} export was served as an HTML page, not data: its download token rotated, re-run to re-discover it (FR-7)",
        map.document_name()
    ))
}

/// A reader failure names the family whose body was unreadable, so the
/// operator sees which export to re-discover (the token-bearing URL is
/// never printed, NFR-12).
pub fn unreadable(map: &FieldMap, error: &quick_xml::Error) -> IngestError {
    IngestError::Parse(format!("the AR {} export could not be read: {error}", map.document_name()))
}



#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_cut_inside_an_accent_never_panics() {
        // Portuguese text is multi-byte and both scans cut a fixed byte
        // window: a slice landing inside an accent would panic (FR-9: never a
        // panic on a bad byte), so the cut has to back off to the boundary.
        let straddling = format!("{}\u{e7}<html>", "x".repeat(399));
        assert_eq!(head_of(&straddling, HTML_WINDOW), "x".repeat(399));
        assert!(!is_html_page(&straddling), "a tag starting past the window is not the export check's job");
        assert!(is_html_page(&format!("<!doctype html><p>{}", "\u{e3}".repeat(300))), "an accented page is still a page");
        assert_eq!(head_of("short", HTML_WINDOW), "short", "a body shorter than the window is kept whole");
    }

    #[test]
    fn the_wire_leaf_value_keeps_the_ar_spelling() {
        assert_eq!(leaf_value(true, "  3230.00  "), "3230");
        assert_eq!(leaf_value(false, "3230.00"), quote("3230.00"));
        assert_eq!(leaf_value(false, "   "), "null");
    }
}
