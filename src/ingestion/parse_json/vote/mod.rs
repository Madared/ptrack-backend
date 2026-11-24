//! Roll-call, party-block and recorded-divergence mapping for the JSON
//! export (tech-lead rulings A3/A4).
//!
//! Verified against the live portal on 2026-11-23 for XV, XVI and XVII:
//! `IniEventos[].Votacao[]` states the roll call at RESULT level; group
//! tallies and named divergers arrive in one `detalhe` HTML string, absent
//! groups in `ausencias`. Full nominal ballots appear only under
//! `DetalheVotacao` (rare); party blocks are never expanded into ballots
//! (NFR-3). A2 split: DTOs and orchestration here, item classification in
//! [`blocks`], divergence extraction in [`divergers`].

pub(crate) mod blocks;
pub(crate) mod divergers;
pub(crate) mod writers;

use serde::Deserialize;

use super::Maybe;
use crate::db::ingest::InitiativeRows;
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::parse::Target;
use crate::ingestion::parse_json::initiatives::RawInitiative;
use crate::ingestion::parse_json::{null_list, opaque, text};
use writers::{RollCallCtx, one_roll_call};

/// `IniEventos[].Votacao[]` as published (lowercase keys, alias-covered).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawRollCall {
    #[serde(rename = "id", alias = "Id")]
    pub identifier: Maybe,
    #[serde(rename = "data", alias = "Data")]
    pub stated_date: Maybe,
    #[serde(rename = "descricao", alias = "Descricao")]
    pub description: Maybe,
    #[serde(rename = "detalhe", alias = "Detalhe")]
    pub detail_html: Maybe,
    #[serde(rename = "resultado", alias = "Resultado")]
    pub result: Maybe,
    #[serde(rename = "reuniao", alias = "Reuniao")]
    pub meeting: Maybe,
    #[serde(rename = "tipoReuniao", alias = "TipoReuniao")]
    pub meeting_type: Maybe,
    #[serde(rename = "unanime", alias = "Unanime")]
    pub unanimous: Maybe,
    #[serde(rename = "ausencias", alias = "Ausencias")]
    #[serde(default, deserialize_with = "null_list")]
    pub absences: Vec<Maybe>,
    #[serde(rename = "publicacao", alias = "Publicacao")]
    #[serde(default, deserialize_with = "null_list")]
    pub publication: Vec<RawPublication>,
    /// Deputy-level ballots, when the payload states them (A3.1).
    #[serde(
        rename = "DetalheVotacao",
        alias = "detalheVotacao",
        alias = "DetalhesVotacao",
        alias = "detalhesVotacao"
    )]
    #[serde(default, deserialize_with = "null_list")]
    pub ballots: Vec<RawBallot>,
}

/// One `publicacao[]` entry: the official gazette reference (the join key
/// for later ballot carriers).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawPublication {
    #[serde(rename = "URLDiario", alias = "urldiario")]
    pub gazette_url: Maybe,
    #[serde(rename = "pubTipo", alias = "PubTipo")]
    pub series: Maybe,
    #[serde(rename = "pubNr", alias = "PubNr")]
    pub issue: Maybe,
    #[serde(rename = "pubdt", alias = "PubDt")]
    pub published: Maybe,
}

/// One stated deputy ballot (only consumed when `DetalheVotacao` exists).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawBallot {
    #[serde(rename = "CadId", alias = "cadId", alias = "DepCadId", alias = "idCadastro")]
    pub registration_id: Maybe,
    #[serde(rename = "Nome", alias = "nome", alias = "DepNomeCompleto")]
    pub name: Maybe,
    #[serde(rename = "Sigla", alias = "sigla", alias = "GpSigla", alias = "GP")]
    pub acronym: Maybe,
    #[serde(rename = "Voto", alias = "voto", alias = "DescVoto", alias = "votoDesc")]
    pub vote: Maybe,
}

/// Write every roll call of one initiative: the event row, its published
/// party blocks, its recorded divergers, and full nominal ballots only
/// where the payload states them (the row writing itself is in
/// [`writers`]).
pub fn roll_calls(
    raw: &RawInitiative,
    target: &Target,
    index: &DeputyIndex,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    let Some(initiative_id) = opaque(&raw.initiative_id) else { return };
    let legislature_id = text(&raw.legislature_id).unwrap_or_else(|| target.legislature_id.clone());
    let ctx = RollCallCtx { initiative_id: &initiative_id, legislature_id: &legislature_id, target, index };
    for event in &raw.events {
        for vote in &event.roll_calls {
            one_roll_call(event, vote, &ctx, rows, warnings);
        }
    }
}
