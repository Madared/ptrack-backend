//! InformacaoBase + RegistoBiografico parsing (FR-9): DTOs with serde
//! discipline (container-level `rename_all`, an `alias` only for the portal's
//! genuine casing exceptions, `default` everywhere, no `deny_unknown_fields`),
//! plus the two entry points `parse_json` re-exports. Mapping is in
//! [`reference_rows`] and [`roster`]. A5 §B: every holding identifier is
//! English; the AR spellings are serde wire literals only.

pub(crate) mod reference_rows;
pub(crate) mod registry;
pub(crate) mod roster;

use serde::Deserialize;

use super::{Maybe, body_of, null_list, root};
use crate::db::ingest::{DeputiesRows, ReferenceRows};
use crate::ingestion::IngestError;
use crate::ingestion::Source;
use crate::ingestion::parse::{Payload, Target};

/// Root of `InformacaoBase<Leg>_json.txt`: an object, not a bare array.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct InformacaoBase {
    /// The legislature this file documents.
    #[serde(rename = "DetalheLegislatura")]
    pub legislature_detail: Option<RawLegislature>,
    /// Parliamentary groups: the served `parties` list.
    #[serde(rename = "GruposParlamentares", alias = "gruposParlamentares")]
    #[serde(default, deserialize_with = "null_list")]
    pub parliamentary_groups: Vec<RawGroup>,
    /// Everyone on the legislature's lists, substitutes included.
    #[serde(default, deserialize_with = "null_list")]
    #[serde(rename = "Deputados")]
    pub deputies: Vec<RawDeputy>,
}

/// `DetalheLegislatura`: the AR's own session record (id, acronym, dates).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawLegislature {
    /// AR internal id, kept for audit; the published acronym is the row key.
    pub id: Maybe,
    /// Roman legislature acronym as published, e.g. `XVII`: the AR's short
    /// spelling of the legislature, and the row key every file family carries
    /// (the serde literal below is its wire name).
    #[serde(rename = "sigla")]
    pub acronym: Maybe,
    #[serde(rename = "dtini", alias = "dtIni")]
    pub start_date: Maybe,
    #[serde(rename = "dtfim", alias = "dtFim")]
    pub end_date: Maybe,
}

/// `GruposParlamentares[]`: the published group name plus its acronym.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawGroup {
    #[serde(rename = "nome")]
    pub name: Maybe,
    #[serde(rename = "sigla")]
    pub acronym: Maybe,
}

/// One `Deputados[]` entry.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawDeputy {
    /// Biographic/cad id: the key `RegistoBiografico` and initiative author
    /// lists use too (AD-6).
    #[serde(rename = "DepCadId", alias = "depCadId")]
    pub registration_id: Maybe,
    #[serde(rename = "DepNomeCompleto")]
    pub full_name: Maybe,
    #[serde(rename = "DepNomeParlamentar")]
    pub parliamentary_name: Maybe,
    /// Electoral circle name (`Açores`, `Lisboa`, `Europa`, …).
    #[serde(rename = "DepCPDes", alias = "DepCpDes")]
    pub constituency: Maybe,
    /// Group affiliations inside this legislature.
    #[serde(rename = "DepGP", alias = "DepGp")]
    #[serde(default, deserialize_with = "null_list")]
    pub affiliations: Vec<RawAffiliation>,
    /// Situations: `Efetivo`, `Suplente`, `Renunciou`, …
    /// Situations: `Efetivo`, `Suplente`, `Renunciou`, …
    #[serde(rename = "DepSituacao")]
    #[serde(default, deserialize_with = "null_list")]
    pub situations: Vec<RawSituation>,
    #[serde(rename = "LegDes")]
    pub legislature_label: Maybe,
}

/// One `DepGP[]` entry: a group membership with its stated date range.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAffiliation {
    #[serde(rename = "gpSigla")]
    pub acronym: Maybe,
    #[serde(rename = "gpDtInicio")]
    pub start_date: Maybe,
    #[serde(rename = "gpDtFim")]
    pub end_date: Maybe,
}

/// One `DepSituacao[]` entry: the seat-status label (the date range is not
/// read; only "is this person seated" decides the mandate).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawSituation {
    #[serde(rename = "sioDes")]
    pub label: Maybe,
}

/// Root of `RegistoBiografico<Leg>_json.txt`: a bare array of cad records.
pub type BioRegistry = Vec<RawBio>;

/// One biographic record; only the mandate-bearing fields are read here.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawBio {
    #[serde(rename = "CadId")]
    pub registration_id: Maybe,
    #[serde(rename = "CadNomeCompleto")]
    pub full_name: Maybe,
    /// Per-legislature affiliation history.
    #[serde(rename = "CadDeputadoLegis")]
    #[serde(default, deserialize_with = "null_list")]
    pub legislature_history: Vec<RawBioLegislature>,
}

/// One `CadDeputadoLegis[]` entry: the seat, group and party as recorded.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawBioLegislature {
    #[serde(rename = "LegDes")]
    pub legislature_label: Maybe,
    #[serde(rename = "CeDes")]
    pub constituency: Maybe,
    #[serde(rename = "GpSigla")]
    pub acronym: Maybe,
    #[serde(rename = "ParSigla")]
    pub party_acronym: Maybe,
}

/// `legislatures` + `parties` rows from the InformacaoBase payload.
pub fn reference(payloads: &[Payload], target: &Target) -> Result<(ReferenceRows, Vec<String>), IngestError> {
    let base = informacao_base(payloads)?;
    Ok(reference_rows::rows(&base, target))
}

/// `deputy` + `mandate` rows, cross-checked against the biographic registry.
pub fn deputies(payloads: &[Payload], target: &Target) -> Result<(DeputiesRows, Vec<String>), IngestError> {
    let base = informacao_base(payloads)?;
    let registry: Option<BioRegistry> = match body_of(payloads, Source::BioRegistry) {
        Some(payload) => Some(root(&payload.text)?),
        None => None,
    };
    Ok(roster::rows(&base, registry.as_ref(), target))
}

/// Decode the one family both entry points need.
fn informacao_base(payloads: &[Payload]) -> Result<InformacaoBase, IngestError> {
    let payload = body_of(payloads, Source::GroupInfo).ok_or_else(|| {
        IngestError::Parse("no InformacaoBase payload was fetched for this dataset".into())
    })?;
    root(&payload.text)
}
