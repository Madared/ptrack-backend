//! Dataset write models (FR-14): the shapes `ingestion` hands to `db::write`
//! inside one transaction per dataset. Plain structs over `domain/` types,
//! plus the `votacao` outcome columns and the `votacao_partido` row shape that
//! only the AR's party-level blocks state (tech-lead ruling A3). Owned by t5.

use crate::db::DbError;
use crate::db::write::Tx;
use crate::domain::{
    Deputado, DeputadoMandate, Initiative, Legislatura, Partido, RollCallVote, VoteKind, VoteRecord,
};

/// Roll-call fields the AR publishes beside the ballot data (A3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoteOutcome {
    /// Unanimity, only when the payload states it.
    pub unanime: Option<bool>,
    /// Meeting number as published (`reuniao`).
    pub meeting: Option<String>,
    /// Meeting kind as published (`tipoReuniao`, e.g. `RP`).
    pub meeting_type: Option<String>,
    /// Official gazette reference (`publicacao`): t6's join key for DAR votes.
    pub publication: Option<String>,
    /// Verbatim AR result string (`resultado`).
    pub outcome_raw: Option<String>,
}

/// One roll call plus its published outcome columns (A3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollCallRow {
    /// The roll-call event row.
    pub vote: RollCallVote,
    /// Published outcome columns beside it.
    pub outcome: VoteOutcome,
}

/// One published party-level block inside a roll call (tech-lead ruling A3).
/// These are the AR's own group tallies: they are NEVER expanded into deputy
/// ballots (`voto`), which would publish inferred data as an official record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyVoteRow {
    /// Roll call the block belongs to.
    pub votacao_id: String,
    /// Acronym exactly as published (opaque, AD-6).
    pub party_key: String,
    /// Normalized outcome of the block (FR-6 vocabulary).
    pub vote: VoteKind,
    /// Original AR string, kept only when `vote` is `other` (contract §4).
    pub raw_vote: Option<String>,
    /// Members in the block, only when the AR states the number.
    pub member_count: Option<i32>,
}

/// Rows written by the `legislaturas` / `partidos` reference replace.
#[derive(Debug, Clone, Default)]
pub struct ReferenceRows {
    /// Legislatures discovered in this payload.
    pub legislaturas: Vec<Legislatura>,
    /// Parties / parliamentary groups as published.
    pub partidos: Vec<Partido>,
}

impl ReferenceRows {
    /// The `legislaturas` half of an InformacaoBase parse.
    pub fn only_legislaturas(self) -> ReferenceRows {
        ReferenceRows {
            legislaturas: self.legislaturas,
            partidos: Vec::new(),
        }
    }

    /// The `partidos` half of an InformacaoBase parse.
    pub fn only_partidos(self) -> ReferenceRows {
        ReferenceRows {
            legislaturas: Vec::new(),
            partidos: self.partidos,
        }
    }
}

/// One deputy person plus the AR page it derives from (contract §5.4).
#[derive(Debug, Clone)]
pub struct DeputadoRow {
    /// Person row (opaque cad id + published name).
    pub person: Deputado,
    /// AR source page, when the payload states one.
    pub source_url: Option<String>,
}

/// Rows written by the `deputados` replace.
#[derive(Debug, Clone, Default)]
pub struct DeputiesRows {
    /// Person rows.
    pub deputados: Vec<DeputadoRow>,
    /// Person × legislature mandates (contract §5.3, tech-lead decision 3).
    pub mandates: Vec<DeputadoMandate>,
    /// Reference rows these mandates' foreign keys need (inserted only when
    /// absent, so an authoritative reference replace is never overwritten).
    pub closure: ReferenceRows,
}

/// Rows written by the `iniciativas` replace.
#[derive(Debug, Clone, Default)]
pub struct InitiativeRows {
    /// Initiative rows with embedded authors and trail events.
    pub iniciativas: Vec<Initiative>,
    /// Roll-call events, one per `IniEventos[].Votacao[]` entry.
    pub votacoes: Vec<RollCallRow>,
    /// Deputy-level ballots — ONLY what a payload states (A3).
    pub votos: Vec<VoteRecord>,
    /// Party-level blocks, never expanded into `votos` (A3).
    pub party_votes: Vec<PartyVoteRow>,
    /// Legislature the export names and dates, for the same FK closure.
    pub closure: Vec<Legislatura>,
}

/// Rows produced for one served dataset, in the shape the writers consume.
#[derive(Debug, Clone)]
pub enum DatasetRows {
    /// `legislaturas` / `partidos` replace.
    Reference(ReferenceRows),
    /// `deputados` replace (persons + mandates).
    Deputies(DeputiesRows),
    /// `iniciativas` replace (initiatives, roll calls, blocks, ballots).
    Initiatives(InitiativeRows),
}

impl DatasetRows {
    /// Rows counted into `ingestion_freshness.row_count` for the dataset.
    pub fn row_count(&self) -> i32 {
        match self {
            DatasetRows::Reference(r) => {
                i32::try_from(r.legislaturas.len() + r.partidos.len()).unwrap_or(i32::MAX)
            }
            DatasetRows::Deputies(d) => {
                i32::try_from(d.deputados.len() + d.mandates.len()).unwrap_or(i32::MAX)
            }
            DatasetRows::Initiatives(i) => {
                i32::try_from(i.iniciativas.len()).unwrap_or(i32::MAX)
            }
        }
    }

    /// True when the replace would publish nothing (FR-14 wipe guard input).
    pub fn is_empty(&self) -> bool {
        self.row_count() == 0
    }

    /// Write the replace inside the caller's transaction (FR-14): the FK
    /// closure first (insert-only), then the dataset's own rows.
    pub async fn write(&self, tx: &mut Tx<'_>) -> Result<(), DbError> {
        match self {
            DatasetRows::Reference(r) => crate::db::write::reference::write_reference(tx, r).await,
            DatasetRows::Deputies(d) => {
                crate::db::write::reference::write_closure(tx, &d.closure).await?;
                crate::db::write::deputados::write_deputies(tx, d).await
            }
            DatasetRows::Initiatives(i) => {
                crate::db::write::reference::write_legislatura_closure(tx, &i.closure).await?;
                crate::db::write::iniciativas::write_iniciativas(tx, i).await
            }
        }
    }
}
