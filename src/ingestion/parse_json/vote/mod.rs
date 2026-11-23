//! Roll-call, party-block and ballot mapping for the JSON export (A3).
//!
//! Verified against the live portal on 2026-11-23 for XV, XVI and XVII:
//! `IniEventos[].Votacao[]` states the roll call at RESULT level — group
//! tallies arrive as one HTML string in `detalhe`, absent groups in
//! `ausencias` — and carries no deputy-level list. Deputy ballots appear only
//! under `DetalheVotacao`; when a payload does not carry that key this module
//! writes ZERO `voto` rows and never expands a party block into them (NFR-3).
//!
//! A2 split: DTOs here, block/ballot mapping in [`blocks`].

pub(crate) mod blocks;

use chrono::NaiveDate;
use serde::Deserialize;

use super::Maybe;
use crate::db::ingest::{InitiativeRows, RollCallRow, VoteOutcome};
use crate::domain::RollCallVote;
use crate::ingestion::parse::Target;
use crate::ingestion::parse_json::{date, flag, note, null_list, opaque, text};
use crate::ingestion::parse_json::iniciativas::RawIniciativa;
use blocks::{ballots_of, blocks_of, publication_of};

/// `IniEventos[].Votacao[]` as published (lowercase keys, alias-covered).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawVotacao {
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

/// One `publicacao[]` entry: the official gazette reference (t6's join key).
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
    pub cad_id: Maybe,
    #[serde(rename = "Nome", alias = "nome", alias = "DepNomeCompleto")]
    pub name: Maybe,
    #[serde(rename = "Sigla", alias = "sigla", alias = "GpSigla", alias = "GP")]
    pub acronym: Maybe,
    #[serde(rename = "Voto", alias = "voto", alias = "DescVoto", alias = "votoDesc")]
    pub vote: Maybe,
}

/// Write every roll call of one iniciativa: the event row, its published
/// party blocks, and deputy ballots ONLY where the payload states them.
pub fn roll_calls(
    raw: &RawIniciativa,
    target: &Target,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    let Some(iniciativa_id) = opaque(&raw.ini_id) else { return };
    let legislatura_id = text(&raw.ini_leg).unwrap_or_else(|| target.legislatura_id.clone());
    for event in &raw.ini_eventos {
        for vote in &event.votacao {
            let Some(vote_date) = vote_date(&vote.stated_date, &event.data_fase) else {
                note(warnings, "roll call states no date, and neither does its event: skipped");
                continue;
            };
            let Some(votacao_id) = opaque(&vote.identifier) else {
                note(warnings, "roll call without an id: skipped");
                continue;
            };
            let result = text(&vote.result);
            rows.votacoes.push(row_of(&votacao_id, &iniciativa_id, &legislatura_id, vote_date, vote, result.clone(), target));
            blocks_of(&votacao_id, vote, rows, warnings);
            ballots_of(&votacao_id, vote, rows);
        }
    }
}

/// One `votacao` row with its published outcome columns (A3).
fn row_of(
    votacao_id: &str,
    iniciativa_id: &str,
    legislatura_id: &str,
    vote_date: NaiveDate,
    vote: &RawVotacao,
    result: Option<String>,
    target: &Target,
) -> RollCallRow {
    RollCallRow {
        vote: RollCallVote {
            id: votacao_id.to_string(),
            iniciativa_id: iniciativa_id.to_string(),
            legislatura_id: legislatura_id.to_string(),
            vote_date,
            title: text(&vote.description),
            result: result.clone(),
            source_url: Some(
                vote.publication
                    .first()
                    .and_then(|p| text(&p.gazette_url))
                    .unwrap_or_else(|| target.page_url.clone()),
            ),
        },
        outcome: VoteOutcome {
            unanime: flag(&vote.unanimous),
            meeting: text(&vote.meeting),
            meeting_type: text(&vote.meeting_type),
            publication: publication_of(&vote.publication),
            outcome_raw: result,
        },
    }
}

/// Vote date: the roll call's own date, else its parent event's date (A3:
/// `vote_date` is NOT NULL and a roll call is never dated by guesswork).
fn vote_date(stated: &Maybe, fallback: &Maybe) -> Option<NaiveDate> {
    date(stated).or_else(|| date(fallback))
}
