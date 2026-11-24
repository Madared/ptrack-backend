//! Format dispatch and the shared parse contract t6 plugs into (FR-9): the
//! AR serves JSON as `text/plain` and XML for historical legislatures, so the
//! mapper is chosen from the body — the export name only says which file was
//! fetched. Owned by t5; `parse_xml` is t6's half. Tests: `parse/tests`.

use crate::db::ingest::DatasetRows;
use crate::domain::norm::norm;
use crate::ingestion::Source;
use crate::ingestion::Dataset;
use crate::ingestion::IngestError;
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::parse_json;
use crate::ingestion::parse_xml;

/// Encoding of one fetched AR document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Current-legislature exports: bare arrays or wrapper objects (t5).
    Json,
    /// Historical and DAR exports (t6's `parse_xml`).
    Xml,
}

/// One fetched payload plus where it came from.
#[derive(Debug, Clone)]
pub struct Payload {
    /// Which portal file family this body belongs to.
    pub source: Source,
    /// Exact download URL it was fetched from (FR-8 audit key).
    pub url: String,
    /// Served media type.
    pub media: String,
    /// Body text.
    pub text: String,
}

/// What parsed rows must be keyed to.
#[derive(Debug, Clone)]
pub struct Target {
    /// Legislature the payloads cover, as the portal names it (`XVII`).
    pub legislature_id: String,
    /// Open-data portal page for the family: every row's `source_url`.
    pub page_url: String,
}

/// Sniff the encoding from the body: `[`/`{` is JSON, a leading tag is XML.
/// The BOM is skipped first — Rust does not treat `U+FEFF` as whitespace and
/// every measured AR XML export opens with it (FR-9 normalization). An HTML
/// error page also sniffs as XML; `parse_xml` rejects it by root element.
pub fn sniff(body: &str) -> Format {
    let head = body.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
    if head.starts_with('<') {
        Format::Xml
    } else {
        Format::Json
    }
}

/// The format of one payload, from the body: the raw cache is keyed by family
/// and legislature, so a re-run can be handed either carrier of the same
/// legislature — the equivalence tests prove both map to the same rows (DoD).
pub fn format_of(payload: &Payload) -> Format {
    sniff(&payload.text)
}

/// Roman legislature label (`XVII`, `17`, `XVII Legislatura`) as a number.
/// The portal names every folder by its roman numeral and the AR spells the
/// same value in `IniLeg`/`LegDes`, so this is the only join between them.
/// `Constituinte` and anything unparseable yield `None`.
pub fn roman_to_number(label: &str) -> Option<i32> {
    let token = norm(label);
    let token = token.split_whitespace().next().unwrap_or("");
    if token.is_empty() {
        return None;
    }
    if token.chars().all(|c| c.is_ascii_digit()) {
        return token.parse().ok();
    }
    let values: Vec<i32> = token.chars().map(roman_value).collect::<Option<_>>()?;
    // Right-to-left scan: a value below the running maximum subtracts (IV = 4).
    let mut total = 0i32;
    let mut max = 0i32;
    for value in values.iter().rev() {
        if *value < max {
            total -= value;
        } else {
            total += value;
            max = *value;
        }
    }
    (total > 0 && total < 100).then_some(total)
}

fn roman_value(letter: char) -> Option<i32> {
    match letter {
        'i' => Some(1),
        'v' => Some(5),
        'x' => Some(10),
        'l' => Some(50),
        'c' => Some(100),
        'd' => Some(500),
        'm' => Some(1000),
        _ => None,
    }
}

/// Parse every payload a dataset needs into rows, plus the warnings (skipped
/// records, unmapped values, XML drift notes) the CLI logs. `index` is the A4
/// identity map for recorded divergers (empty = every name is logged, never
/// guessed).
///
/// The t5/t6 contract (FR-9): a JSON body goes to `parse_json`; an XML body to
/// `parse_xml`, which normalizes it into the AR's JSON wire shape and feeds the
/// SAME mapping — one source of truth for the row structs and the A3/A4 rules.
pub fn parse(
    dataset: Dataset,
    payloads: &[Payload],
    target: &Target,
    index: &DeputyIndex,
) -> Result<(DatasetRows, Vec<String>), IngestError> {
    let mapper: fn(
        Dataset,
        &[Payload],
        &Target,
        &DeputyIndex,
    ) -> Result<(DatasetRows, Vec<String>), IngestError> = if payloads.iter().any(|p| format_of(p) == Format::Xml) {
        map_xml
    } else {
        map_json
    };
    mapper(dataset, payloads, target, index)
}

/// The historical half of the contract: any family's XML body.
fn map_xml(
    dataset: Dataset,
    payloads: &[Payload],
    target: &Target,
    index: &DeputyIndex,
) -> Result<(DatasetRows, Vec<String>), IngestError> {
    Ok(match dataset {
        Dataset::Legislatures | Dataset::Parties => {
            let (reference, warnings) = parse_xml::reference(payloads, target)?;
            (DatasetRows::Reference(split_reference(dataset, reference)), warnings)
        }
        Dataset::Deputies => {
            let (rows, warnings) = parse_xml::deputies(payloads, target)?;
            (DatasetRows::Deputies(rows), warnings)
        }
        Dataset::Initiatives => {
            let (rows, warnings) = parse_xml::initiatives(payloads, target, index)?;
            (DatasetRows::Initiatives(rows), warnings)
        }
    })
}

/// The current-legislature half of the contract: JSON bodies (t5).
fn map_json(
    dataset: Dataset,
    payloads: &[Payload],
    target: &Target,
    index: &DeputyIndex,
) -> Result<(DatasetRows, Vec<String>), IngestError> {
    Ok(match dataset {
        Dataset::Legislatures | Dataset::Parties => {
            let (reference, warnings) = parse_json::reference(payloads, target)?;
            (DatasetRows::Reference(split_reference(dataset, reference)), warnings)
        }
        Dataset::Deputies => {
            let (rows, warnings) = parse_json::deputies(payloads, target)?;
            (DatasetRows::Deputies(rows), warnings)
        }
        Dataset::Initiatives => {
            let (rows, warnings) = parse_json::initiatives(payloads, target, index)?;
            (DatasetRows::Initiatives(rows), warnings)
        }
    })
}

/// The reference payload feeds both served datasets: each keeps its half.
fn split_reference(dataset: Dataset, reference: crate::db::ingest::ReferenceRows) -> crate::db::ingest::ReferenceRows {
    match dataset {
        Dataset::Legislatures => reference.only_legislatures(),
        _ => reference.only_parties(),
    }
}

/// Unit tests of the dispatch (the module-directory pattern, as `deputy_index`).
#[cfg(test)]
mod tests;
