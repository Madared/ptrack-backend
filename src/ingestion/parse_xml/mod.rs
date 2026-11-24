//! `parse_xml`: the historical AR XML exports, normalized into the AR's own
//! JSON wire shape (FR-9, AD-12). Owned by t6-ingestion-backfill.
//!
//! The historical `Iniciativas<Leg>.xml` / `InformacaoBase<Leg>.xml` /
//! `RegistoBiografico<Leg>.xml` exports are the .NET serialization of the
//! same objects the JSON exports serve, so this module is a STREAMING
//! NORMALIZER, not a second parser: `quick-xml`'s event reader walks the
//! body once, the per-legislature field map decides what is published, and
//! the result is fed to `parse_json`'s entry points unchanged.
//!
//! Why that split is the design (tech-lead ruling, t6):
//! * the A3/A4 vote-granularity and recorded-divergence rules are NFR-3
//!   critical and live in exactly one place — `parse_json::vote` is not
//!   widened and not duplicated;
//! * the t1 row structs are identical by construction, and the historical
//!   carrier's equivalence with the JSON carrier is testable (`t6 DoD`);
//! * streaming record-at-a-time keeps a 30–120 MB export bounded, while a
//!   whole-document DOM would not be.
//!
//! The intermediate JSON is TRANSIENT: never stored in `raw_fetch`, never
//! logged. Only skip counts and reasons reach the CLI log (FR-8, FR-9).

pub(crate) mod field_map;
pub(crate) mod gazette;
pub(crate) mod initiative;
pub(crate) mod noise;
pub(crate) mod notes;
pub(crate) mod roster;
pub(crate) mod stream;
pub(crate) mod value;
pub(crate) mod wire;

use crate::db::ingest::{DeputiesRows, InitiativeRows, ReferenceRows};
use crate::ingestion::IngestError;
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::parse::{Payload, Target, roman_to_number, sniff};
use crate::ingestion::parse_json;
use crate::ingestion::parse_xml::field_map::FieldMap;
use crate::ingestion::parse_xml::notes::Notes;

/// `legislaturas` + `parties` rows of one historical legislature (FR-9).
pub fn reference(payloads: &[Payload], target: &Target) -> Result<(ReferenceRows, Vec<String>), IngestError> {
    let (wire, notes) = wire_payloads(payloads, target)?;
    let (rows, mut warnings) = parse_json::reference(&wire, target)?;
    warnings.extend(notes.warnings());
    Ok((rows, warnings))
}

/// `deputies` + `mandates` rows of one historical legislature (FR-9).
pub fn deputies(payloads: &[Payload], target: &Target) -> Result<(DeputiesRows, Vec<String>), IngestError> {
    let (wire, notes) = wire_payloads(payloads, target)?;
    let (rows, mut warnings) = parse_json::deputies(&wire, target)?;
    warnings.extend(notes.warnings());
    Ok((rows, warnings))
}

/// `initiatives` rows (trail, roll calls, party blocks, stated ballots,
/// recorded divergers) of one historical legislature (FR-9, A3, A4).
pub fn initiatives(
    payloads: &[Payload],
    target: &Target,
    index: &DeputyIndex,
) -> Result<(InitiativeRows, Vec<String>), IngestError> {
    let (wire, notes) = wire_payloads(payloads, target)?;
    let (rows, mut warnings) = parse_json::initiatives(&wire, target, index)?;
    warnings.extend(notes.warnings());
    Ok((rows, warnings))
}

/// The payload list `parse_json` reads: every XML body replaced by its
/// transient wire JSON, every JSON body left exactly as fetched (a folder
/// can carry both carriers, and both map through the same DTOs).
fn wire_payloads(payloads: &[Payload], target: &Target) -> Result<(Vec<Payload>, Notes), IngestError> {
    let legislature = legislature_of(target);
    let mut notes = Notes::default();
    let mut converted = Vec::with_capacity(payloads.len());
    for payload in payloads {
        if sniff(&payload.text) != crate::ingestion::parse::Format::Xml {
            converted.push(payload.clone());
            continue;
        }
        let map = FieldMap::for_legislature(payload.source, legislature);
        let normalized = stream::normalize(&payload.text, &map)?;
        notes.merge(&normalized.notes);
        converted.push(Payload {
            source: payload.source,
            url: payload.url.clone(),
            media: WIRE_MEDIA.to_string(),
            text: normalized.text,
        });
    }
    Ok((converted, notes))
}

/// The media type of the transient wire shape (never stored, never logged).
const WIRE_MEDIA: &str = "application/json";

/// The legislature number the field map is keyed by: the folder label the
/// export is scoped to, which is the same value every family spells in
/// `IniLeg` / `LegDes` / `sigla` (AD-6).
fn legislature_of(target: &Target) -> i32 {
    roman_to_number(&target.legislature_id).unwrap_or_default()
}
