//! InformacaoBase → `deputies` + `mandates` rows (FR-9).
//!
//! The AR lists every candidate of every list in the same file: substitutes
//! who never took a seat are included. Only records the AR itself marks as
//! seated are published as mandates, and every exclusion is counted and
//! reported, never silently dropped (NFR-11). The RegistoBiografico side is
//! [`registry`]. A2 topic split inside `parse_json/deputy`.

use std::collections::BTreeSet;

use super::reference_rows::party_row;
use super::registry::{add_registry_only, same_acronym, seated_ids};
use super::{BaseInformation, BioRegistry, RawAffiliation, RawDeputy};
use crate::db::ingest::{DeputiesRows, DeputyRow, ReferenceRows};
use crate::domain::norm::norm;
use crate::domain::{Deputy, DeputyMandate, Party, PartyRef};
use crate::ingestion::parse::Target;
use crate::ingestion::parse_json::{note, opaque, text};

/// Any situation whose normalized text starts with this spells "holds a seat"
/// (`Efetivo`, `Efetivo Temporário`, `Efetivo Definitivo`). Compared on
/// `norm()` output, never on the raw value: the AR accents and case-drifts it.
const SEATED: &str = "efetivo";

/// Deputy person rows, mandates, and the reference closure their FKs need.
pub(super) fn rows(
    base: &BaseInformation,
    registry: Option<&BioRegistry>,
    target: &Target,
) -> (DeputiesRows, Vec<String>) {
    let mut warnings = Vec::new();
    let (reference, notes) = super::reference_rows::rows(base, target);
    notes.into_iter().for_each(|n| warnings.push(n));
    let mut parties = reference.parties;
    let published: BTreeSet<String> = parties.iter().map(|p| p.id.clone()).collect();
    let biographies = seated_ids(registry, target);

    let mut rows = DeputiesRows::default();
    let mut skipped = Skipped::default();
    for deputy in &base.deputies {
        let Some((person, mandate)) = pair(deputy, &biographies, target, &mut skipped) else {
            continue;
        };
        if let Some(party) = &mandate.party {
            add_unknown_party(&mut parties, &published, party, &mut warnings);
        }
        rows.deputies.push(person);
        rows.mandates.push(mandate);
    }
    add_registry_only(&mut rows, registry, target);
    rows.closure = ReferenceRows { legislatures: reference.legislatures, parties: parties };
    report(&mut warnings, &skipped);
    (rows, warnings)
}

/// Records the roster excludes, reported as counts.
#[derive(Debug, Default)]
struct Skipped {
    nameless: usize,
    unseated: usize,
    other_legislature: usize,
}

fn report(warnings: &mut Vec<String>, skipped: &Skipped) {
    if skipped.unseated > 0 {
        note(warnings, &format!("{} listed persons state no seat: not published", skipped.unseated));
    }
    if skipped.nameless > 0 {
        note(warnings, &format!("{} persons published without a name: skipped, never invented", skipped.nameless));
    }
    if skipped.other_legislature > 0 {
        note(warnings, &format!("{} rows name another legislature: left for that replace (FR-31)", skipped.other_legislature));
    }
}

/// One deputy pair, or `None` when the payload states no seat or no name.
fn pair(
    deputy: &RawDeputy,
    biographies: &BTreeSet<String>,
    target: &Target,
    skipped: &mut Skipped,
) -> Option<(DeputyRow, DeputyMandate)> {
    let id = opaque(&deputy.registration_id)?;
    let stated = text(&deputy.legislature_label);
    if stated.is_some() && !same_acronym(&stated, &target.legislature_id) {
        skipped.other_legislature += 1;
        return None;
    }
    if !seated(deputy, biographies, &id) {
        skipped.unseated += 1;
        return None;
    }
    let name = named(deputy, skipped)?;
    let short = parliamentary_name(deputy, &name);
    Some((
        person_row(id.clone(), name.clone(), target.legislature_id.clone(), short),
        DeputyMandate {
            deputy_id: id,
            name,
            party: latest_affiliation(&deputy.affiliations),
            constituency: text(&deputy.constituency),
            legislature_id: target.legislature_id.clone(),
        },
    ))
}

/// The person row of one seated deputy, keyed to the roster that states it
/// (A6 ruling 1.1: the parliamentary name belongs to the mandate, not the
/// person). No current-family payload publishes a per-deputy page URL, so the
/// row is stored without one instead of a guessed address (A3). Per A4.1
/// ruling 1b the published short name is stored ONLY when
/// `parliamentary_name` kept it (stated and genuinely different); it is
/// internal identity data, never served (FR-10, AD-3).
fn person_row(id: String, name: String, legislature_id: String, short: Option<String>) -> DeputyRow {
    DeputyRow {
        person: Deputy { id, name },
        legislature_id,
        source_url: None,
        short_name: short.clone(),
        short_name_source: short.map(|_| "informacao_base".to_string()),
    }
}

/// The `DepNomeParlamentar` value, kept only when published AND different
/// from the official name after `norm()` (A4.1: equal spellings would make
/// the second index key a duplicate of the first).
fn parliamentary_name(deputy: &RawDeputy, official: &str) -> Option<String> {
    let short = text(&deputy.parliamentary_name)?;
    (norm(&short) != norm(official)).then_some(short)
}

/// Published name: full name, else the parliamentary name, else the record is
/// skipped with a count (a name is never invented for a person).
fn named(deputy: &RawDeputy, skipped: &mut Skipped) -> Option<String> {
    let name = text(&deputy.full_name)
        .or_else(|| text(&deputy.parliamentary_name))
        .filter(|n| !n.is_empty());
    if name.is_none() {
        skipped.nameless += 1;
    }
    name
}

/// Seated iff the AR states an `Efetivo*` situation, the biography registry
/// lists this cad id, or neither signal exists anywhere in the payload.
fn seated(deputy: &RawDeputy, biographies: &BTreeSet<String>, id: &str) -> bool {
    if deputy.situations.is_empty() && biographies.is_empty() {
        return true;
    }
    biographies.contains(id)
        || deputy
            .situations
            .iter()
            .any(|s| norm(&text(&s.label).unwrap_or_default()).starts_with(SEATED))
}

/// Affiliation with the latest start date: the party at mandate time.
fn latest_affiliation(groups: &[RawAffiliation]) -> Option<PartyRef> {
    let (acronym, _) = groups
        .iter()
        .filter_map(|g| Some((text(&g.acronym)?, text(&g.start_date).unwrap_or_default())))
        .max_by_key(|(_, since)| since.clone())?;
    party_row(Some(acronym), None).map(|p| PartyRef { id: p.id, acronym: p.acronym })
}

/// A mandate may name a group the file's own list omits (a mixed group). The
/// mandate is kept and the group added under its published acronym: dropping
/// the affiliation would lose a stated fact, inventing a name would add one.
fn add_unknown_party(
    parties: &mut Vec<Party>,
    published: &BTreeSet<String>,
    party: &PartyRef,
    warnings: &mut Vec<String>,
) {
    if published.contains(&party.id) || parties.iter().any(|p| p.id == party.id) {
        return;
    }
    parties.push(Party {
        id: party.id.clone(),
        acronym: party.acronym.clone(),
        name: party.acronym.clone(),
    });
    note(warnings, "mandate names a group outside GruposParlamentares: added under its acronym");
}
