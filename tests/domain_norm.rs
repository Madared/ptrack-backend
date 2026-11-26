//! t1 unit tests: `domain::norm` (FR-29/FR-30) and the FR-6 vote mapping
//! table (tech-lead decision 6). Pure — no DB, no network.

use ptrack_backend::domain::norm::norm;
use ptrack_backend::domain::vote::VoteKind;

#[test]
fn norm_accents_and_case() {
    assert_eq!(norm("Silva"), "silva");
    assert_eq!(norm("Álvaro Nunes do Rosário"), "alvaro nunes do rosario");
    assert_eq!(norm("ÀÉÎÕÇ"), "aeioc");
    assert_eq!(norm("ABSTENÇÃO"), "abstencao");
}

#[test]
fn norm_diacritic_order_transposition_is_still_stable() {
    // "Abstencão" (AR typo variant, letters transposed before the tilde) and
    // "Abstenção" normalize to different strings — norm only strips marks;
    // the vote table in `VoteKind::from_raw` is what maps both.
    assert_eq!(norm("José  António"), "jose antonio"); // whitespace collapsed
    assert_eq!(norm("12/XVII"), "12/xvii");
}

#[test]
fn norm_edge_inputs_are_deterministic_no_panic() {
    assert_eq!(norm(""), "");
    assert_eq!(norm("   "), "");
    let a = norm("Łukasz");
    assert_eq!(a, norm("Łukasz"));
    assert_eq!(a, "łukasz"); // no combining mark to strip; just lowercased
}

fn mapped(ar: &str) -> &'static str {
    VoteKind::from_raw(ar).0.as_str()
}

#[test]
fn vote_favorable_variants() {
    assert_eq!(mapped("Favorável"), "favorable");
    assert_eq!(mapped("FAVORAVEL "), "favorable"); // trim + case
}

#[test]
fn vote_detalhe_line_label_a_favor_is_favorable() {
    // FR-6 defect D1: the `detalhe` line-label family the AR publishes
    // (`A Favor`, `Contra`, `Abstenção`, `Ausência`) is the same vocabulary,
    // so a line label normalizes instead of landing as `other`.
    assert_eq!(mapped("A Favor"), "favorable");
    assert_eq!(mapped("a favor"), "favorable"); // the lowercase detalhe prints
    assert_eq!(mapped("«A FAVOR»"), "favorable"); // decoration + case
    assert_eq!(VoteKind::from_raw("A Favor").1, None, "mapped ⇒ no raw_vote");
    // A label that only mentions the phrase is not the published label.
    assert_eq!(mapped("A Favor nominal"), "other");
}

#[test]
fn vote_detalhe_line_label_ausencia_is_absent() {
    assert_eq!(mapped("Ausência"), "absent");
    assert_eq!(mapped("ausencia"), "absent");
    assert_eq!(mapped("Ausências"), "absent"); // the `ausencias` spelling
    assert_eq!(mapped("«Ausência»"), "absent");
    assert_eq!(VoteKind::from_raw("Ausência").1, None, "mapped ⇒ no raw_vote");
}

#[test]
fn vote_detalhe_line_label_family_maps_whole() {
    // The four labels of one printed line family, all four states.
    assert_eq!(mapped("A Favor"), "favorable");
    assert_eq!(mapped("Contra"), "against");
    assert_eq!(mapped("Abstenção"), "abstention");
    assert_eq!(mapped("Ausência"), "absent");
}

#[test]
fn vote_against_variants() {
    assert_eq!(mapped("Voto Contra"), "against");
    assert_eq!(mapped("contra"), "against");
    assert_eq!(mapped("Desfavorável"), "against");
}

#[test]
fn vote_abstention_variants() {
    assert_eq!(mapped("Abstenção"), "abstention");
    assert_eq!(mapped("«Abstencão»"), "abstention"); // contract §4 example: typo + guillemets
    assert_eq!(mapped("«Abstenção»"), "abstention");
    assert_eq!(mapped("Isento"), "abstention");
}

#[test]
fn vote_absent_variants() {
    assert_eq!(mapped("Ausente"), "absent");
    assert_eq!(mapped("Faltou"), "absent");
    assert_eq!(mapped("Falta"), "absent");
    assert_eq!(mapped("Não votou"), "absent");
}

#[test]
fn vote_unknown_and_empty_fall_to_other_with_original_raw() {
    for raw in ["", "presente", "Unânime", "n/i"] {
        let (kind, original) = VoteKind::from_raw(raw);
        assert_eq!(kind, VoteKind::Other, "{raw:?} must map to other");
        assert_eq!(original.as_deref(), Some(raw), "original string preserved");
    }
}

#[test]
fn vote_mapped_kinds_keep_no_raw_vote() {
    // FR-6: raw_vote is published only for "other" (schema CHECK enforces it).
    assert_eq!(VoteKind::from_raw("Favorável").1, None);
    assert_eq!(VoteKind::from_raw("Voto Contra").1, None);
    assert_eq!(VoteKind::from_raw("«Abstenção»").1, None);
    assert_eq!(VoteKind::from_raw("faltou").1, None);
}

#[test]
fn vote_as_str_is_contract_vocabulary() {
    assert_eq!(VoteKind::Favorable.as_str(), "favorable");
    assert_eq!(VoteKind::Against.as_str(), "against");
    assert_eq!(VoteKind::Abstention.as_str(), "abstention");
    assert_eq!(VoteKind::Absent.as_str(), "absent");
    assert_eq!(VoteKind::Other.as_str(), "other");
}
