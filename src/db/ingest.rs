//! Dataset write models (FR-14): the shapes `ingestion` hands to `db::write`
//! inside one transaction per dataset. Plain structs over `domain/` types,
//! plus the roll-call outcome columns and the party-level block row shape
//! that only the AR's published tallies state (tech-lead rulings A3/A4).
//! The A4 granularity report is built in the sibling [`detail`] module.
//! Owned by t5.

pub(crate) mod detail;
pub(crate) mod telemetry;


use crate::db::DbError;
use crate::db::write::Tx;
use crate::domain::{
    Deputado, DeputadoMandate, Initiative, Legislatura, Partido, RollCallVote, VoteKind, VoteRecord,
};

pub use detail::{resolution_summary_lines, row_count_detail, skip_summary_lines};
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

/// One printed name the A4 identity index resolved for a diverger row.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct DeputyIndexRow {
    /// Legislature the mandate belongs to.
    pub legislature_id: String,
    /// Stored `deputado.name_norm` (the exact full-name match key).
    pub name_norm: String,
    /// Stored `deputado.short_name_norm` (A4.1 second key), NULL when the
    /// AR does not publish a short name that differs from the full name.
    pub short_name_norm: Option<String>,
    /// Group acronym of that mandate, when the person sits in a group.
    pub acronym: Option<String>,
    /// Opaque deputy id (AD-6).
    pub deputy_id: String,
}

/// Rows written by the `legislaturas` / `partidos` reference replace.
#[derive(Debug, Clone, Default)]
pub struct ReferenceRows {
    /// Legislatures discovered in this payload.
    pub legislatures: Vec<Legislatura>,
    /// Parties / parliamentary groups as published.
    pub parties: Vec<Partido>,
}

impl ReferenceRows {
    /// The `legislaturas` half of an InformacaoBase parse.
    pub fn only_legislatures(self) -> ReferenceRows {
        ReferenceRows {
            legislatures: self.legislatures,
            parties: Vec::new(),
        }
    }

    /// The `partidos` half of an InformacaoBase parse.
    pub fn only_parties(self) -> ReferenceRows {
        ReferenceRows {
            legislatures: Vec::new(),
            parties: self.parties,
        }
    }
}

/// One deputy person plus the AR page it derives from (contract §5.4).
#[derive(Debug, Clone)]
pub struct DeputyRow {
    /// Person row (opaque cad id + published name).
    pub person: Deputado,
    /// AR source page, when the payload states one.
    pub source_url: Option<String>,
    /// Published parliamentary short name (A4.1), stored ONLY where the AR
    /// states one and `norm()` differs from the official name; never served
    /// (FR-10, AD-3) - it exists for the identity index.
    pub short_name: Option<String>,
    /// Which export stated the short name (`informacao_base` /
    /// `registo_biografico`), audit only (A4.1 ruling 1a).
    pub short_name_source: Option<String>,
}

/// Rows written by the `deputados` replace.
#[derive(Debug, Clone, Default)]
pub struct DeputiesRows {
    /// Person rows.
    pub deputies: Vec<DeputyRow>,
    /// Person x legislature mandates (contract §5.3).
    pub mandates: Vec<DeputadoMandate>,
    /// Reference rows these mandates' foreign keys need (inserted only when
    /// absent, so an authoritative reference replace is never overwritten).
    pub closure: ReferenceRows,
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
