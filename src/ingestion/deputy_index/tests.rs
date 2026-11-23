//! The five A4.1 ruling 1(d) match cases plus the A4 baseline behaviours,
//! as pure unit tests over hand-built index rows — no database, no network.

use super::*;
use crate::db::ingest::DeputyIndexRow;

fn full(leg: &str, name: &str, acronym: &str, id: &str) -> DeputyIndexRow {
    DeputyIndexRow {
        legislature_id: leg.into(),
        name_norm: name.into(),
        short_name_norm: None,
        acronym: Some(acronym.into()),
        deputy_id: id.into(),
    }
}

fn with_short(leg: &str, name: &str, short: &str, acronym: &str, id: &str) -> DeputyIndexRow {
    DeputyIndexRow {
        legislature_id: leg.into(),
        name_norm: name.into(),
        short_name_norm: Some(short.into()),
        acronym: Some(acronym.into()),
        deputy_id: id.into(),
    }
}

fn index() -> DeputyIndex {
    DeputyIndex::build(vec![
        full("XVII", "maria silva", "PS", "101"),
        with_short("XVII", "rui nuno oliveira garcia da rocha", "rui rocha", "IL", "102"),
        full("XVII", "joao neves", "PS", "103"),
        full("XVII", "ana costA", "BE", "104"),
        full("XVII", "Ana Costa", "PCP", "105"),
        with_short("XVI", "carlos joao pereira", "carlos pereira", "PSD", "201"),
        full("XVII", "paulo neto", "PS", "106"),
    ])
}

#[test]
fn case1_unique_full_name_hit_resolves_through_the_full_key() {
    let r = index().resolve("XVII", "Maria Silva", "PS");
    assert_eq!(
        r,
        Resolution::Unique {
            candidate: Candidate { deputy_id: "101".into(), acronym: Some("PS".into()) },
            key: NameKey::Full,
        }
    );
}

#[test]
fn case2_full_miss_unique_short_hit_with_acronym_agreement_resolves() {
    let r = index().resolve("XVII", "Rui Rocha", "IL");
    assert_eq!(r.deputy_id(), Some("102"));
    assert!(matches!(r, Resolution::Unique { key: NameKey::Parliamentary, .. }));
}

#[test]
fn case3_short_hit_with_contradicting_acronym_is_never_accepted() {
    // The printed (PS) contradicts the mandate party IL: skip, never re-link.
    assert_eq!(index().resolve("XVII", "Rui Rocha", "PS"), Resolution::PartyMismatch);
    // A short name printed with no acronym cannot positively agree either.
    assert_eq!(index().resolve("XVII", "Rui Rocha", ""), Resolution::PartyMismatch);
}

#[test]
fn case4_two_short_name_collisions_are_ambiguous_not_first_wins() {
    let index = DeputyIndex::build(vec![
        with_short("XVII", "full one", "zé silva", "PS", "1"),
        with_short("XVII", "full two", "zé silva", "PS", "2"),
    ]);
    assert_eq!(index.resolve("XVII", "Ze Silva", "PS"), Resolution::Ambiguous);
}

#[test]
fn case5_both_keys_hitting_different_people_is_conflicting() {
    // "Ana Costa" is one person's official name and another's short name.
    let index = DeputyIndex::build(vec![
        full("XVII", "ana costa", "BE", "10"),
        with_short("XVII", "other person", "Ana Costa", "BE", "20"),
    ]);
    assert_eq!(
        index.resolve("XVII", "Ana Costa", "BE"),
        Resolution::Conflicting { full_id: "10".into(), short_id: "20".into() }
    );
}

#[test]
fn same_person_under_both_keys_is_not_a_conflict() {
    let r = index().resolve("XVII", "Paulo Neto", "PS"); // short absent entirely
    assert_eq!(r.deputy_id(), Some("106"));
    let both = DeputyIndex::build(vec![with_short("XVII", "x y", "x y z", "PS", "7")]);
    assert_eq!(both.resolve("XVII", "X Y", "PS").deputy_id(), Some("7"));
    assert!(matches!(both.resolve("XVII", "X Y", "PS"), Resolution::Unique { key: NameKey::Full, .. }));
}

#[test]
fn short_name_equal_to_full_name_is_never_indexed_twice() {
    let idx = DeputyIndex::build(vec![with_short("XVII", "maria silva", "maria silva", "PS", "1")]);
    // Only the Full key exists for it: a printed hit resolves as full_name.
    let r = idx.resolve("XVII", "Maria Silva", "PS");
    assert!(matches!(r, Resolution::Unique { key: NameKey::Full, .. }));
}

#[test]
fn full_name_homonyms_narrow_by_acronym_and_ambiguous_stays_skipped() {
    assert_eq!(index().resolve("XVII", "Ana Costa", "PCP").deputy_id(), Some("105"));
    assert_eq!(index().resolve("XVII", "Ana Costa", "PAN"), Resolution::Ambiguous);
}

#[test]
fn ratified_unique_full_hit_with_contradicting_acronym_is_party_mismatch() {
    assert_eq!(index().resolve("XVII", "Maria Silva", "CH"), Resolution::PartyMismatch);
}

#[test]
fn names_never_link_across_legislatures() {
    assert_eq!(index().resolve("XVII", "Carlos Pereira", "PSD"), Resolution::Unknown);
    assert_eq!(index().resolve("XVI", "Carlos Pereira", "PSD").deputy_id(), Some("201"));
}

#[test]
fn empty_index_degrades_gracefully() {
    let empty = DeputyIndex::build(Vec::new());
    assert!(empty.is_empty());
    assert_eq!(empty.resolve("XVII", "A B", "PS"), Resolution::Unknown);
}
