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

use chrono::NaiveDate;
use serde::Deserialize;

use super::Maybe;
use crate::db::ingest::{InitiativeRows, RollCallRow, VoteOutcome};
use crate::domain::RollCallVote;
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::parse::Target;
use crate::ingestion::parse_json::initiatives::RawInitiative;
use crate::ingestion::parse_json::{date, flag, note, null_list, opaque, text};
use blocks::{ballots_of, blocks_of, classify};
use divergers::diverger_rows;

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
/// party blocks, its recorded divergers, and full nominal ballots only where
/// the payload states them.
pub fn roll_calls(
    raw: &RawInitiative,
    target: &Target,
    index: &DeputyIndex,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    let Some(initiative_id) = opaque(&raw.initiative_id) else { return };
    let legislature_id = text(&raw.legislature_id).unwrap_or_else(|| target.legislature_id.clone());
    for event in &raw.events {
        for vote in &event.roll_calls {
            let Some(vote_date) = vote_date(&vote.stated_date, &event.data_fase) else {
                note(warnings, "roll call states no date, and neither does its event: skipped");
                continue;
            };
            let Some(roll_call_row_id) = opaque(&vote.identifier) else {
                note(warnings, "roll call without an id: skipped");
                continue;
            };
            let result = text(&vote.result);
            let stated = text(&vote.detail_html);
            let classified = classify(&stated);
            rows.roll_calls.push(row_of(
                &roll_call_row_id,
                &initiative_id,
                &legislature_id,
                vote_date,
                vote,
                result.clone(),
                target,
            ));
            blocks_of(&roll_call_row_id, &classified.items, vote, rows, warnings);
            let nominal_count = rows.ballots.len();
            ballots_of(&roll_call_row_id, vote, rows);
            let has_nominal_list = rows.ballots.len() > nominal_count;
            diverger_rows(
                &roll_call_row_id,
                &legislature_id,
                &classified,
                index,
                has_nominal_list,
                rows,
            );
        }
    }
}

/// One `votacao` row with its published outcome columns (A3).
fn row_of(
    roll_call_id: &str,
    initiative_id: &str,
    legislature_id: &str,
    vote_date: NaiveDate,
    vote: &RawRollCall,
    result: Option<String>,
    target: &Target,
) -> RollCallRow {
    RollCallRow {
        vote: RollCallVote {
            id: roll_call_id.to_string(),
            iniciativa_id: initiative_id.to_string(),
            legislatura_id: legislature_id.to_string(),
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
            unanimous: flag(&vote.unanimous),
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

/// Compact gazette reference (`publication`): t6's join key for attaching
/// later ballot carriers to a known roll call.
pub(super) fn publication_of(items: &[RawPublication]) -> Option<String> {
    let rendered: Vec<String> = items
        .iter()
        .filter_map(|p| {
            let series = text(&p.series)?;
            let issue = text(&p.issue).unwrap_or_default();
            let published = text(&p.published).unwrap_or_default();
            Some(format!("{series} n.\u{ba} {issue} de {published}"))
        })
        .collect();
    (!rendered.is_empty()).then(|| rendered.join("; "))
}
