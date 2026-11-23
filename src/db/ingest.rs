//! Dataset write models (FR-14): the shapes `ingestion` hands to `db::write`
//! inside one transaction per dataset. Plain structs over `domain/` types,
//! plus the roll-call outcome columns and the party-level block row shape
//! that only the AR's published tallies state (tech-lead rulings A3/A4).
//! The A4 granularity report is built in the sibling [`detail`] module.
//! Owned by t5.

pub(crate) mod detail;
pub(crate) mod roster;
pub(crate) mod telemetry;


use crate::db::DbError;
use crate::db::write::Tx;
use crate::domain::{Initiative, Legislatura, RollCallVote, VoteKind, VoteRecord};

pub use detail::{resolution_summary_lines, row_count_detail, skip_summary_lines};
pub use roster::{DeputyIndexRow, DeputyRow, DeputiesRows, ReferenceRows};
pub use telemetry::SkipTelemetry;

/// Roll-call fields the AR publishes beside the ballot data (A3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VoteOutcome {
    /// Unanimity, only when the payload states it.
    pub unanimous: Option<bool>,
    /// Meeting number as published (`reuniao`).
    pub meeting: Option<String>,
    /// Meeting kind as published (`tipoReuniao`, e.g. `RP`).
    pub meeting_type: Option<String>,
    /// Official gazette reference (`publicacao`): the join key for later
    /// ballot carriers.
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
/// ballots, which would publish inferred data as an official record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyVoteRow {
    /// Roll call the block belongs to.
    pub roll_call_id: String,
    /// Acronym exactly as published (opaque, AD-6).
    pub party_acronym: String,
    /// Normalized outcome of the block (FR-6 vocabulary).
    pub vote: VoteKind,
    /// Original AR string, kept only when `vote` is `other` (contract §4).
    pub raw_vote: Option<String>,
    /// Members in the block, only when the AR states the number (A4 §2).
    pub member_count: Option<i32>,
}

/// Rows written by the `iniciativas` replace.
#[derive(Debug, Clone, Default)]
pub struct InitiativeRows {
    /// Initiative rows with embedded authors and trail events.
    pub initiatives: Vec<Initiative>,
    /// Roll-call events, one per `IniEventos[].Votacao[]` entry.
    pub roll_calls: Vec<RollCallRow>,
    /// Deputy-level ballots — ONLY what a payload states (A3/A4): full
    /// nominal lists (`roll_call`) and named divergers (`recorded_divergence`).
    pub ballots: Vec<VoteRecord>,
    /// Party-level blocks, never expanded into `ballots` (A3).
    pub party_votes: Vec<PartyVoteRow>,
    /// A4 skip-and-log telemetry of the divergence extraction.
    pub telemetry: SkipTelemetry,
    /// Legislature the export names and dates, for the same FK closure.
    pub closure: Vec<Legislatura>,
}

impl InitiativeRows {
    /// Count the initiatives' published trail events (detail row count).
    pub fn event_count(&self) -> usize {
        self.initiatives.iter().map(|i| i.events.len()).sum()
    }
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
    /// Rows counted into `ingestion_freshness.row_count` for the dataset:
    /// the PRIMARY-ENTITY count (A4 §5 — t6 and `/meta` depend on it; it is
    /// deliberately not "rows touched").
    pub fn row_count(&self) -> i32 {
        match self {
            DatasetRows::Reference(r) => {
                i32::try_from(r.legislatures.len() + r.parties.len()).unwrap_or(i32::MAX)
            }
            DatasetRows::Deputies(d) => {
                i32::try_from(d.deputies.len() + d.mandates.len()).unwrap_or(i32::MAX)
            }
            DatasetRows::Initiatives(i) => i32::try_from(i.initiatives.len()).unwrap_or(i32::MAX),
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
                crate::db::write::deputies::write_deputies(tx, d).await
            }
            DatasetRows::Initiatives(i) => {
                crate::db::write::reference::write_legislature_closure(tx, &i.closure).await?;
                crate::db::write::initiatives::write_initiatives(tx, i).await
            }
        }
    }
}
