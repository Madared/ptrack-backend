//! InformacaoBase + RegistoBiografico parsing (FR-9): DTOs with serde
//! discipline (container-level `rename_all`, `alias` only for the portal's
//! genuine casing exceptions, `default` everywhere, no `deny_unknown_fields`),
//! plus the two entry points `parse_json` re-exports. Mapping is in [`rows`].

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
    /// Parliamentary groups: the served `partidos` list.
    #[serde(rename = "GruposParlamentares", alias = "gruposParlamentares")]
    #[serde(default, deserialize_with = "null_list")]
    pub parliamentary_groups: Vec<RawGroup>,
    /// Everyone on the legislature's lists, substitutes included.
    #[serde(default, deserialize_with = "null_list")]
    #[serde(rename = "Deputados")]
    pub deputies: Vec<RawDeputy>,
}

/// `DetalheLegislatura`: `{dtfim, dtini, id, sigla, siglaAntiga}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawLegislature {
    /// AR internal id, kept for audit; the row key is the sigla (see `rows`).
    pub id: Maybe,
    /// Roman sigla as published, e.g. `XVII`.
    pub sigla: Maybe,
    #[serde(rename = "dtini", alias = "dtIni")]
    pub dtini: Maybe,
    #[serde(rename = "dtfim", alias = "dtFim")]
    pub dtfim: Maybe,
}

/// `GruposParlamentares[]`: `{nome, sigla}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawGroup {
    pub nome: Maybe,
    pub sigla: Maybe,
}

/// One `Deputados[]` entry.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawDeputy {
    /// Biographic/cad id: the key `RegistoBiografico` and iniciativa author
    /// lists use too (AD-6).
    #[serde(rename = "DepCadId", alias = "depCadId")]
    pub dep_cad_id: Maybe,
    #[serde(rename = "DepNomeCompleto")]
    pub dep_nome_completo: Maybe,
    #[serde(rename = "DepNomeParlamentar")]
    pub dep_nome_parlamentar: Maybe,
    /// Electoral circle name (`Açores`, `Lisboa`, `Europa`, …).
    #[serde(rename = "DepCPDes", alias = "DepCpDes")]
    pub dep_cp_des: Maybe,
    /// Group affiliations inside this legislature.
    #[serde(rename = "DepGP", alias = "DepGp")]
    #[serde(default, deserialize_with = "null_list")]
    pub dep_gp: Vec<RawAffiliation>,
    /// Situations: `Efetivo`, `Suplente`, `Renunciou`, …
    #[serde(default, deserialize_with = "null_list")]
    pub dep_situacao: Vec<RawSituation>,
    #[serde(rename = "LegDes")]
    pub leg_des: Maybe,
}

/// One `DepGP[]` entry: `{gpDtFim, gpDtInicio, gpId, gpSigla}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAffiliation {
    pub gp_sigla: Maybe,
    pub gp_dt_inicio: Maybe,
    pub gp_dt_fim: Maybe,
}

/// One `DepSituacao[]` entry: `{sioDes, sioDtFim, sioDtInicio}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawSituation {
    pub sio_des: Maybe,
}

/// Root of `RegistoBiografico<Leg>_json.txt`: a bare array of cad records.
pub type BioRegistry = Vec<RawBio>;

/// One biographic record; only the mandate-bearing fields are read here.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawBio {
    #[serde(rename = "CadId")]
    pub cad_id: Maybe,
    #[serde(rename = "CadNomeCompleto")]
    pub cad_nome_completo: Maybe,
    /// Per-legislature affiliation history.
    #[serde(rename = "CadDeputadoLegis")]
    #[serde(default, deserialize_with = "null_list")]
    pub cad_deputado_legis: Vec<RawBioLegislature>,
}

/// One `CadDeputadoLegis[]` entry: `{CeDes, GpSigla, LegDes, ParSigla, …}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawBioLegislature {
    #[serde(rename = "LegDes")]
    pub leg_des: Maybe,
    #[serde(rename = "CeDes")]
    pub ce_des: Maybe,
    #[serde(rename = "GpSigla")]
    pub gp_sigla: Maybe,
    #[serde(rename = "ParSigla")]
    pub par_sigla: Maybe,
}

/// `legislaturas` + `partidos` rows from the InformacaoBase payload.
pub fn reference(payloads: &[Payload], target: &Target) -> Result<(ReferenceRows, Vec<String>), IngestError> {
    let base = informacao_base(payloads)?;
    Ok(reference_rows::rows(&base, target))
}

/// `deputado` + `mandato` rows, cross-checked against the biographic registry.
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
