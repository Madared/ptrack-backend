//! JSON parsing for the current-legislature AR exports (FR-9). Serde
//! discipline per STYLE rev 3: container-level `rename_all`, an `alias` only
//! for genuine casing exceptions, `default` on every optional, and never
//! `deny_unknown_fields` (upstream adds keys).
//!
//! This file holds the shared coercion helpers; the format-specific DTOs and
//! their mapping live in the topic files (tech-lead ruling A2). Every leaf is
//! a [`Maybe`]: the AR mixes strings, numbers and booleans per key, and a
//! typed `String` field would abort a whole payload on one type change.

pub(crate) mod deputado;
pub(crate) mod iniciativas;
pub(crate) mod vote;

pub use deputado::{deputies, reference};
pub use iniciativas::initiatives;

use chrono::NaiveDate;
use serde::Deserialize;

use crate::domain::norm::norm;
use crate::ingestion::IngestError;
use crate::ingestion::Source;
use crate::ingestion::parse::Payload;

/// Values the AR uses inside a field to mean "no value".
const SENTINELS: [&str; 5] = ["—", "-", "<null/>", "n/a", ""];

/// One upstream scalar, whatever shape the export happens to use.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Scalar {
    /// Quoted value (the common case).
    Text(String),
    /// Unquoted number; `19.0`-style ids included.
    Number(f64),
    /// Unquoted boolean.
    Flag(bool),
}

/// An optional AR field: absent, `null` and sentinel spellings all mean `None`.
pub type Maybe = Option<Scalar>;

/// Decode a whole payload. Never `deny_unknown_fields`: extra keys are dropped.
pub(crate) fn root<T>(body: &str) -> Result<T, IngestError>
where
    T: for<'de> Deserialize<'de>,
{
    serde_json::from_str(body).map_err(|e| IngestError::Parse(e.to_string()))
}

/// Unknown keys are ignored, and `null` in place of a list reads as empty:
/// the AR writes `"Votacao": null` for a phase with no votes, so a typed
/// `Vec` field would abort the whole payload on one honest null (FR-9).
pub fn null_list<'d, T, D>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    T: serde::Deserialize<'d>,
    D: serde::Deserializer<'d>,
{
    Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
}

/// The payload of one family, when this dataset's file list contains it.
pub(crate) fn body_of<'a>(payloads: &'a [Payload], source: Source) -> Option<&'a Payload> {
    payloads.iter().find(|p| p.source == source)
}

/// Record one parse warning, deduplicated: the live payloads would otherwise
/// repeat the same note thousands of times in the CLI log.
pub fn note(warnings: &mut Vec<String>, message: &str) {
    if !warnings.iter().any(|w| w == message) {
        warnings.push(message.to_string());
    }
}

/// Opaque identifier (AD-6): numbers keep their integer spelling.
pub fn opaque(value: &Maybe) -> Option<String> {
    match value {
        Some(Scalar::Text(t)) => clean(t),
        Some(Scalar::Number(n)) if n.fract() == 0.0 && *n >= 0.0 => Some(format!("{n:.0}")),
        Some(Scalar::Number(n)) => Some(n.to_string()),
        Some(Scalar::Flag(b)) => Some(b.to_string()),
        None => None,
    }
}

/// Published text value, sentinel-cleaned, never invented.
pub fn text(value: &Maybe) -> Option<String> {
    opaque(value)
}

/// Stated integer, only when the payload states one.
pub fn number(value: &Maybe) -> Option<i32> {
    match value {
        Some(Scalar::Number(n)) => i32::try_from(*n as i64).ok(),
        Some(Scalar::Text(t)) => clean(t).and_then(|t| t.parse::<i32>().ok()),
        _ => None,
    }
}

/// Stated boolean. The AR spells unanimity as the word `"unanime"`.
pub fn flag(value: &Maybe) -> Option<bool> {
    match value {
        Some(Scalar::Flag(b)) => Some(*b),
        Some(Scalar::Text(t)) => match norm(t).as_str() {
            "unanime" | "sim" | "true" => Some(true),
            "nao" | "false" => Some(false),
            _ => None,
        },
        Some(Scalar::Number(_)) | None => None,
    }
}

/// Stated date, tolerating `YYYY-MM-DD`, a timestamp suffix and the
/// `DD-MM-YYYY` drift of older exports. `None` = the payload states none.
pub fn date(value: &Maybe) -> Option<NaiveDate> {
    let raw = text(value)?;
    let head = raw.split('T').next().unwrap_or(&raw).trim();
    for format in ["%Y-%m-%d", "%d-%m-%Y", "%d/%m/%Y"] {
        if let Ok(parsed) = NaiveDate::parse_from_str(head, format) {
            return Some(parsed);
        }
    }
    None
}

/// Trim, drop the sentinel spellings, keep everything else verbatim.
fn clean(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!SENTINELS.contains(&trimmed)).then(|| trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Maybe {
        Some(Scalar::Text(s.into()))
    }
    fn n(v: f64) -> Maybe {
        Some(Scalar::Number(v))
    }

    #[test]
    fn ids_are_coerced_to_opaque_strings_and_sentinels_vanish() {
        assert_eq!(opaque(&t(" 315160 ")).as_deref(), Some("315160"));
        assert_eq!(opaque(&n(9008.0)).as_deref(), Some("9008"));
        assert_eq!(opaque(&n(19.0)).as_deref(), Some("19"));
        for raw in ["—", "-", "<null/>", "n/a", "", "   "] {
            assert_eq!(text(&t(raw)), None, "{raw} must normalize to None");
        }
        assert_eq!(text(&t("Aprovado")).as_deref(), Some("Aprovado"));
    }

    #[test]
    fn numbers_dates_and_flags_only_from_stated_values() {
        assert_eq!(number(&n(230.0)), Some(230));
        assert_eq!(number(&t("42")), Some(42));
        assert_eq!(number(&t("quarenta e dois")), None);
        assert_eq!(flag(&t("unanime")), Some(true));
        assert_eq!(flag(&Some(Scalar::Flag(false))), Some(false));
        assert_eq!(flag(&t("talvez")), None);
        assert_eq!(date(&t("2026-03-10")).map(|d| d.to_string()), Some("2026-03-10".into()));
        assert_eq!(date(&t("2026-03-10T00:00:00")).map(|d| d.to_string()), Some("2026-03-10".into()));
        assert_eq!(date(&t("10-03-2026")).map(|d| d.to_string()), Some("2026-03-10".into()));
        assert_eq!(date(&t("—")), None);
    }

    #[test]
    fn extra_keys_and_null_lists_never_break_a_payload() {
        #[derive(Debug, Default, Deserialize)]
        #[serde(rename_all = "PascalCase", default)]
        struct Tiny {
            nome: Maybe,
            #[serde(deserialize_with = "null_list")]
            votacao: Vec<String>,
        }
        let parsed: Tiny = root(r#"{"Nome":"PSD","Votacao":null,"Unexpected":{"deep":[1,2]}}"#).unwrap();
        assert_eq!(text(&parsed.nome).as_deref(), Some("PSD"));
        assert!(parsed.votacao.is_empty());
        let missing: Tiny = root("{}").unwrap();
        assert_eq!(missing.nome, None);
    }

    #[test]
    fn warnings_are_deduplicated() {
        let mut notes = Vec::new();
        note(&mut notes, "same");
        note(&mut notes, "same");
        assert_eq!(notes, ["same".to_string()]);
    }
}

