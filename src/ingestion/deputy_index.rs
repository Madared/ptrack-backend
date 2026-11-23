//! A4 identity resolution for recorded divergers: the AR `detalhe` names
//! people without cad ids, so a printed name is resolved by LOOKUP, never by
//! guess. The index is built once per ingestion run from one `db/` query
//! (`deputado ⋈ mandato ⋈ partido`, NFR-8: no per-name query) and passed to
//! the pure parser by reference. Owned by t5.

use std::collections::HashMap;

use crate::db::ingest::DeputyIndexRow;
use crate::domain::norm::norm;

/// One candidate a printed name could point at.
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
    /// Exactly one deputy matches — the only accepted outcome (A4 §3).
    Unique(Candidate),
    /// No deputy in this legislature has that normalized name.
    Unknown,
    /// Two or more deputies share the name and the acronym cannot narrow it.
    Ambiguous,
    /// The acronym matches no candidate of this name (never re-attributed).
    PartyMismatch,
}

/// `(legislature, name_norm) -> candidates`, exact-match only.
#[derive(Debug, Default)]
pub struct DeputyIndex {
    entries: HashMap<(String, String), Vec<Candidate>>,
}

impl DeputyIndex {
    /// Build the index from the single run query's rows. One deputy with
    /// several mandates in one legislature collapses on its `name_norm`;
    /// duplicates are kept because the acronym tie-breaker needs them.
    pub fn build(rows: Vec<DeputyIndexRow>) -> DeputyIndex {
        let mut index = DeputyIndex::default();
        for row in rows {
            let key = (norm(&row.legislature_id).to_uppercase(), norm(&row.name_norm));
            index.entries.entry(key).or_default().push(Candidate {
                deputy_id: row.deputy_id,
                acronym: row.acronym,
            });
        }
        index
    }

    /// True when the index holds no people at all (a `--dataset iniciativas`
    /// run before any deputies exist): every diverger is then `unknown_deputy`
    /// and the run still succeeds (A4 §3 graceful degradation).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Resolve one printed name + printed acronym inside one legislature.
    /// Matching is exact on `norm(name)` — no fuzzy, no cross-legislature
    /// fallback (a same-name deputy of another legislature never links).
    pub fn resolve(&self, legislature_id: &str, name: &str, acronym: &str) -> Resolution {
        let key = (norm(legislature_id).to_uppercase(), norm(name));
        let Some(candidates) = self.entries.get(&key) else {
            return Resolution::Unknown;
        };
        if candidates.len() == 1 {
            let only = candidates[0].clone();
            // A stated acronym that contradicts the sole candidate's mandate
            // is a mismatch signal, never a reason to re-attribute (A4 §1
            // `party_mismatch`); a mandate without a stored group still
            // accepts the exact name match.
            if !acronym.is_empty() && !only.acronym.is_none() {
                let wanted = norm(acronym).to_uppercase();
                if only.acronym.as_deref().is_some_and(|a| norm(a).to_uppercase() != wanted) {
                    return Resolution::PartyMismatch;
                }
            }
            return Resolution::Unique(only);
        }
        // Two or more same-name deputies: the printed acronym may narrow it.
        let wanted = norm(acronym).to_uppercase();
        let mut matched: Vec<Candidate> = candidates
            .iter()
            .filter(|c| c.acronym.as_deref().is_some_and(|a| norm(a).to_uppercase() == wanted))
            .cloned()
            .collect();
        match matched.len() {
            1 => Resolution::Unique(matched.remove(0)),
            0 => Resolution::PartyMismatch,
            _ => Resolution::Ambiguous,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(leg: &str, name: &str, acronym: &str, id: &str) -> DeputyIndexRow {
        DeputyIndexRow {
            legislature_id: leg.into(),
            name_norm: name.into(),
            acronym: Some(acronym.into()),
            deputy_id: id.into(),
        }
    }

    fn index() -> DeputyIndex {
        DeputyIndex::build(vec![
            row("XVII", "maria silva", "PS", "101"),
            row("XVII", "Maria Silva", "PSD", "102"),
            row("XVI", "maria silva", "PS", "201"),
            row("XVII", "rui rocha", "IL", "103"),
        ])
    }

    #[test]
    fn unique_names_resolve_through_the_exact_norm_match() {
        assert_eq!(
            index().resolve("XVII", "Rui Rocha", "IL"),
            Resolution::Unique(Candidate {
                deputy_id: "103".into(),
                acronym: Some("IL".into())
            })
        );
    }

    #[test]
    fn same_name_resolves_only_when_the_acronym_narrows_it_to_one() {
        assert_eq!(
            index().resolve("XVII", "Maria Silva", "PSD").deputy_id(),
            Some("102")
        );
        assert_eq!(index().resolve("XVII", "Maria Silva", ""), Resolution::PartyMismatch);
    }

    #[test]
    fn ambiguity_is_two_matches_even_after_the_acronym() {
        let rows = vec![row("XVII", "joao santos", "PS", "1"), row("XVII", "João Santos", "PS", "2")];
        let index = DeputyIndex::build(rows);
        assert_eq!(index.resolve("XVII", "Joao Santos", "PS"), Resolution::Ambiguous);
    }

    #[test]
    fn names_never_link_across_legislatures() {
        assert_eq!(index().resolve("XVII", "Maria Silva", "PS").deputy_id(), Some("101"));
        assert!(matches!(index().resolve("XV", "rui rocha", "IL"), Resolution::Unknown));
    }

    #[test]
    fn empty_index_degrades_gracefully() {
        assert!(DeputyIndex::build(Vec::new()).is_empty());
        assert!(matches!(
            DeputyIndex::build(Vec::new()).resolve("XVII", "A B", "PS"),
            Resolution::Unknown
        ));
    }

    #[test]
    fn unique_name_with_a_contradicting_acronym_is_a_party_mismatch() {
        assert_eq!(index().resolve("XVII", "Rui Rocha", "PS"), Resolution::PartyMismatch);
    }

    impl Resolution {
        fn deputy_id(&self) -> Option<&str> {
            match self {
                Resolution::Unique(c) => Some(&c.deputy_id),
                _ => None,
            }
        }
    }
}
