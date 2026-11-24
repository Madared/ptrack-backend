//! Format dispatch and the shared parse contract t6 plugs into (FR-9): the AR
//! serves JSON as `text/plain` and XML for historical legislatures, so the
//! format is sniffed from the body, never from a file name. Owned by t5;
//! `parse_xml` is t6's half of this contract.

use crate::db::ingest::DatasetRows;
use crate::domain::norm::norm;
use crate::ingestion::Dataset;
use crate::ingestion::IngestError;
use crate::ingestion::Source;
use crate::ingestion::parse_json;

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

/// Sniff the encoding from the body. JSON exports start with `[` or `{`;
/// anything opening with a tag is XML — including the HTML error pages the
/// portal serves as `text/plain`, which must not be parsed as data.
pub fn sniff(body: &str) -> Format {
    if body.trim_start().starts_with('<') {
        Format::Xml
    } else {
        Format::Json
    }
}

/// Roman legislature label (`XVII`, `17`, `XVII Legislatura`) as a number.
/// The portal names every folder by its roman numeral and the AR spells the same
/// value in `IniLeg`/`LegDes`, so this is the only join needed between them.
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

/// Parse every payload a dataset needs into rows, plus the human-readable
/// warnings (skipped records, unmapped values) the CLI logs. `index` is the
/// A4 deputy identity map for recorded divergers (empty index = every
/// diverger is logged, never guessed).
pub fn parse(
    dataset: Dataset,
    payloads: &[Payload],
    target: &Target,
    index: &crate::ingestion::deputy_index::DeputyIndex,
) -> Result<(DatasetRows, Vec<String>), IngestError> {
    for p in payloads {
        if sniff(&p.text) == Format::Xml {
            return Err(IngestError::Parse(format!(
                "{} is an XML payload: historical formats belong to t6 (parse_xml)",
                p.url
            )));
        }
    }
    let (rows, warnings) = match dataset {
        Dataset::Legislatures | Dataset::Parties => {
            let (reference, warnings) = parse_json::reference(payloads, target)?;
            let rows = match dataset {
                Dataset::Legislatures => reference.only_legislatures(),
                _ => reference.only_parties(),
            };
            (DatasetRows::Reference(rows), warnings)
        }
        Dataset::Deputies => {
            let (rows, warnings) = parse_json::deputies(payloads, target)?;
            (DatasetRows::Deputies(rows), warnings)
        }
        Dataset::Initiatives => {
            let (rows, warnings) = parse_json::initiatives(payloads, target, index)?;
            (DatasetRows::Initiatives(rows), warnings)
        }
    };
    Ok((rows, warnings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ingest::ReferenceRows;

    fn target() -> Target {
        Target {
            legislature_id: "XVII".into(),
            page_url: "https://example.invalid/p".into(),
        }
    }

    fn payloads(text: &str) -> Vec<Payload> {
        vec![Payload {
            source: Source::Initiatives,
            url: "https://example.invalid/x".into(),
            media: "text/plain".into(),
            text: text.into(),
        }]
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
    }

    #[test]
    fn an_xml_payload_is_referred_to_t6_instead_of_guessing() {
        let err = parse(Dataset::Initiatives, &payloads("<root/>"), &target(), &crate::ingestion::deputy_index::DeputyIndex::default()).unwrap_err();
        assert!(matches!(err, IngestError::Parse(_)), "{err}");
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
}
