//! A4 identity resolution for recorded divergers, as amended by tech-lead
//! ruling A4.1: the AR `detalhe` names people without cad ids, so a printed
//! name is resolved by LOOKUP with precedence, never by guess. The index is
//! built once per dataset run from one `db/` query (`deputies ⋈ mandates ⋈
//! parties`, NFR-8: no per-name query) and passed to the pure parser by
//! reference.
//!
//! Key order (A4.1 ruling 1c): **official full name first, published
//! parliamentary short name second, short only on a full-name miss.** A
//! short-name match is accepted only when exactly one deputy of the
//! legislature carries it AND the printed acronym agrees with that deputy's
//! mandate party — a wrong match attributes a political vote to the wrong
//! person, strictly worse than a skip (NFR-3, NFR-11). Both keys matching
//! different deputies is [`Resolution::Conflicting`]: skipped, never picked.
//! No fuzzy matching, tokenising, suffix stripping or initial comparison,
//! ever. Owned by t5.

use std::collections::HashMap;

use crate::db::ingest::DeputyIndexRow;
use crate::domain::norm::norm;
use crate::domain::NameKey;

/// Identity of one candidate a printed name could point at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// Opaque deputy id (AD-6).
    pub deputy_id: String,
    /// Group acronym of the mandate in this legislature, as stored.
    pub acronym: Option<String>,
}

/// Outcome of resolving one printed name within one legislature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// Exactly one deputy matched — the only accepted outcome. `key` states
    /// which published spelling matched (stored on the row, A4.1).
    Unique { candidate: Candidate, key: NameKey },
    /// Neither key holds this name in this legislature.
    Unknown,
    /// Two or more candidates and the published discriminator cannot
    /// narrow to one.
    Ambiguous,
    /// The printed acronym contradicts the only candidate's mandate party
    /// (ratified A4 §3 rule, A4.1 1c.2): never re-attributed.
    PartyMismatch,
    /// Both keys matched but resolve to different deputies (A4.1 1c.3):
    /// skipped with both ids, never resolved by picking one.
    Conflicting { full_id: String, short_id: String },
}

impl Resolution {
    /// The resolved deputy id, when accepted.
    pub fn deputy_id(&self) -> Option<&str> {
        match self {
            Resolution::Unique { candidate, .. } => Some(&candidate.deputy_id),
            _ => None,
        }
    }
}

/// `(legislature, kind, norm(name)) -> candidates`, exact-match only.
#[derive(Debug, Default)]
pub struct DeputyIndex {
    entries: HashMap<(String, NameKey, String), Vec<Candidate>>,
}

impl DeputyIndex {
    /// Build the index from the single run query's rows. A short name equal
    /// to the official name after `norm()` is never indexed (the writer
    /// stores it NULL, A4.1 ruling 1b); the guard here keeps the invariant
    /// even against hand-built rows.
    pub fn build(rows: Vec<DeputyIndexRow>) -> DeputyIndex {
        let mut index = DeputyIndex::default();
        for row in rows {
            let leg = norm(&row.legislature_id).to_uppercase();
            let full = norm(&row.name_norm);
            let entry = Candidate { deputy_id: row.deputy_id.clone(), acronym: row.acronym.clone() };
            index
                .entries
                .entry((leg.clone(), NameKey::Full, full.clone()))
                .or_default()
                .push(entry);
            let short = row.short_name_norm.as_deref().map(norm).unwrap_or_default();
            if !short.is_empty() && short != full {
                index
                    .entries
                    .entry((leg, NameKey::Parliamentary, short))
                    .or_default()
                    .push(Candidate { deputy_id: row.deputy_id, acronym: row.acronym });
            }
        }
        index
    }

    /// True when the index holds no people at all (a `--dataset iniciativas`
    /// run before any deputies exist): every diverger is then
    /// `unknown_deputy` and the run still succeeds (A4 §3 degradation).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolve one printed name + printed acronym inside one legislature,
    /// full name first (A4.1 ruling 1c order and guards).
    pub fn resolve(&self, legislature_id: &str, name: &str, acronym: &str) -> Resolution {
        let leg = norm(legislature_id).to_uppercase();
        let key = norm(name);
        let full = self.candidates(&leg, NameKey::Full, &key);
        let short = self.candidates(&leg, NameKey::Parliamentary, &key);
        match full.len() {
            0 => resolve_short(&short, acronym),
            1 => resolve_full_one(&full, &short, acronym),
            _ => resolve_full_many(&full, acronym),
        }
    }

    fn candidates(&self, leg: &str, kind: NameKey, name_norm: &str) -> Vec<Candidate> {
        self.entries
            .get(&(leg.to_string(), kind, name_norm.to_string()))
            .cloned()
            .unwrap_or_default()
    }
}

/// A4.1 1c.1: unique full-name hit; the ratified stricter guard — a stated
/// acronym contradicting the mandate party is `party_mismatch`, never
/// re-attributed. A consistent short-name hit on a DIFFERENT person is a
/// conflict (1c.3), never a silent precedence.
fn resolve_full_one(full: &[Candidate], short: &[Candidate], acronym: &str) -> Resolution {
    let only = &full[0];
    if contradicts(only, acronym) {
        return Resolution::PartyMismatch;
    }
    let other = short_conflicting(only, short);
    match other {
        Some(short_id) => Resolution::Conflicting { full_id: only.deputy_id.clone(), short_id },
        None => Resolution::Unique { candidate: only.clone(), key: NameKey::Full },
    }
}

/// Any short-name candidate that is a different person: homonym lists
/// (several deputies under one short name) flag the first foreign id — the
/// skip is the point, the ids go to the gap report (A4.1 1c.3).
fn short_conflicting(only: &Candidate, short: &[Candidate]) -> Option<String> {
    short.iter().map(|c| c.deputy_id.clone()).find(|id| *id != only.deputy_id)
}

/// A4.1 1c.1: two or more full-name candidates narrow by the printed
/// acronym; anything but exactly one is skipped `ambiguous_name`.
fn resolve_full_many(full: &[Candidate], acronym: &str) -> Resolution {
    let wanted = norm(acronym).to_uppercase();
    let matched: Vec<Candidate> = full
        .iter()
        .filter(|c| c.acronym.as_deref().is_some_and(|a| norm(a).to_uppercase() == wanted))
        .cloned()
        .collect();
    if matched.len() == 1 {
        return Resolution::Unique { candidate: matched[0].clone(), key: NameKey::Full };
    }
    Resolution::Ambiguous
}

/// A4.1 1c.2: the short key is accepted only when unique outright AND the
/// printed acronym positively agrees with the mandate party.
fn resolve_short(short: &[Candidate], acronym: &str) -> Resolution {
    match short.len() {
        0 => Resolution::Unknown,
        1 if agrees(&short[0], acronym) => Resolution::Unique {
            candidate: short[0].clone(),
            key: NameKey::Parliamentary,
        },
        1 => Resolution::PartyMismatch,
        _ => Resolution::Ambiguous,
    }
}

/// The printed acronym states a party and it is not the candidate's.
fn contradicts(candidate: &Candidate, acronym: &str) -> bool {
    let wanted = norm(acronym).to_uppercase();
    !wanted.is_empty()
        && candidate.acronym.as_deref().is_some_and(|a| norm(a).to_uppercase() != wanted)
}

/// Short-name acceptance requires positive agreement: an empty printed
/// acronym never "agrees" (A4.1 1c.2), unlike the full path where a bare
/// name match is the ratified A4 §3 behaviour.
fn agrees(candidate: &Candidate, acronym: &str) -> bool {
    let wanted = norm(acronym).to_uppercase();
    !wanted.is_empty()
        && candidate
            .acronym
            .as_deref()
            .is_some_and(|a| norm(a).to_uppercase() == wanted)
}

#[cfg(test)]
mod tests;
