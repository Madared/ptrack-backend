//! Reference- and person-side dataset row shapes: the rows the
//! `legislaturas` / `partidos` / `deputados` replaces write, plus the
//! identity row the A4/A4.1 deputy index is built from. Split from
//! `db::ingest` under the module-directory pattern A2 grants; the public
//! paths `db::ingest::{ReferenceRows, DeputyRow, DeputiesRows,
//! DeputyIndexRow}` are unchanged. Owned by t5.

use crate::domain::{Deputy, DeputyMandate, Legislature, Party};

/// One printed name the A4 identity index resolved for a diverger row.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct DeputyIndexRow {
    /// Legislature the mandate belongs to.
    pub legislature_id: String,
    /// Stored `deputies.name_norm` (the exact full-name match key).
    pub name_norm: String,
    /// Stored `deputy_parliamentary_names.short_name_norm` for THIS
    /// legislature (A4.1 second key, A6 ruling 1), NULL when that roster
    /// publishes no short name differing from the full name.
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
    pub legislatures: Vec<Legislature>,
    /// Parties / parliamentary groups as published.
    pub parties: Vec<Party>,
}

impl ReferenceRows {
    /// The `legislatures` half of an InformacaoBase parse.
    pub fn only_legislatures(self) -> ReferenceRows {
        ReferenceRows {
            legislatures: self.legislatures,
            parties: Vec::new(),
        }
    }

    /// The `parties` half of an InformacaoBase parse.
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
    pub person: Deputy,
    /// Legislature whose roster published this row: the parliamentary name is
    /// keyed `(deputy, legislature)` (A6 ruling 1.1), so the writer needs the
    /// era the row speaks for; it is the parser's own `target.legislature_id`.
    pub legislature_id: String,
    /// AR source page, when the payload states one.
    pub source_url: Option<String>,
    /// Published parliamentary short name of THIS legislature's roster (A4.1),
    /// stored ONLY where the AR states one and `norm()` differs from the
    /// official name; never served (FR-10, AD-3) - it exists for the identity
    /// index.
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
    pub mandates: Vec<DeputyMandate>,
    /// Reference rows these mandates' foreign keys need (inserted only when
    /// absent, so an authoritative reference replace is never overwritten).
    pub closure: ReferenceRows,
}
