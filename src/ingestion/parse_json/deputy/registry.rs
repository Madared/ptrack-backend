//! RegistoBiografico side of the deputies dataset: the registry is the AR's
//! own record of who sat in a legislature, so it both confirms the InformacaoBase
//! roster and supplies the people that file omits. Split from the deputy
//! mapping under tech-lead ruling A2 (topic file inside the pre-approved
//! `parse_json/deputy` module directory).

use std::collections::BTreeSet;

use super::reference_rows::party_row;
use super::{BioRegistry, RawBio, RawBioLegislature};
use crate::db::ingest::{DeputiesRows, DeputyRow};
use crate::domain::norm::norm;
use crate::domain::{Deputy, DeputyMandate, PartyRef};
use crate::ingestion::parse::Target;
use crate::ingestion::parse_json::{opaque, text};

/// Cad ids the biographic registry lists for the legislature being written.
pub(super) fn seated_ids(registry: Option<&BioRegistry>, target: &Target) -> BTreeSet<String> {
    let Some(registry) = registry else { return BTreeSet::new() };
    registry
        .iter()
        .filter(|bio| entry(bio, target).is_some())
        .filter_map(|bio| opaque(&bio.registration_id))
        .collect()
}

/// The registry entry of the legislature being written, when it states one.
pub(super) fn entry<'a>(bio: &'a RawBio, target: &Target) -> Option<&'a RawBioLegislature> {
    bio.legislature_history
        .iter()
        .find(|l| same_acronym(&text(&l.legislature_label), &target.legislature_id))
}

/// Legislature label comparison, tolerant of the AR's `xvii` / `XVII Legislatura`
/// drift (the label is the row key, AD-6).
pub(super) fn same_acronym(value: &Option<String>, wanted: &str) -> bool {
    let Some(value) = value else { return false };
    norm(value).split_whitespace().next().unwrap_or_default() == norm(wanted)
}

/// People the registry lists for this legislature that InformacaoBase omits:
/// the registry is the AR's seat record, so they are published as deputies.
pub(super) fn add_registry_only(
    rows: &mut DeputiesRows,
    registry: Option<&BioRegistry>,
    target: &Target,
) {
    let Some(registry) = registry else { return };
    let known: BTreeSet<String> = rows.mandates.iter().map(|m| m.deputy_id.clone()).collect();
    for bio in registry {
        let (Some(id), Some(entry)) = (opaque(&bio.registration_id), entry(bio, target)) else { continue };
        if known.contains(&id) {
            continue;
        }
        let name = text(&bio.full_name).unwrap_or_else(|| id.clone());
        rows.deputies.push(DeputyRow {
            person: Deputy { id: id.clone(), name: name.clone() },
            // The registry entry is read for the target roster, so the person
            // is keyed to that legislature (A6 ruling 1.1).
            legislature_id: target.legislature_id.clone(),
            // RegistoBiografico states no per-person page URL and no
            // parliamentary name (measured: 0 `CadNomeParlamentar` keys),
            // so both stay NULL — never guessed, never derived (A4.1 1b).
            source_url: None,
            short_name: None,
            short_name_source: None,
        });
        rows.mandates.push(mandate(&id, &name, entry, target));
    }
}

/// Mandate from a registry entry: circle and group exactly as published there.
fn mandate(id: &str, name: &str, entry: &RawBioLegislature, target: &Target) -> DeputyMandate {
    DeputyMandate {
        deputy_id: id.to_string(),
        name: name.to_string(),
        party: party_row(text(&entry.acronym), None).map(|p| PartyRef { id: p.id, acronym: p.acronym }),
        constituency: text(&entry.constituency),
        legislature_id: target.legislature_id.clone(),
    }
}
