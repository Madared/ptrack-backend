//! Trail records of one initiative: `IniEventos[]` phases, the published
//! author lists and the document links (contract §5.6/§5.7). Split from the
//! initiative DTO file under tech-lead ruling A2.

use serde::Deserialize;

use super::RawInitiative;
use crate::domain::{Author, Event};
use crate::ingestion::parse_json::{Maybe, date, null_list, text};
use crate::ingestion::parse_json::vote::RawRollCall;

/// One `IniEventos[]` phase entry.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawEvent {
    /// Phase name (`Entrada`, `Votação na generalidade`, …).
    #[serde(rename = "Fase")]
    pub phase: Maybe,
    #[serde(rename = "DataFase")]
    pub phase_date: Maybe,
    #[serde(rename = "ObsFase")]
    pub phase_note: Maybe,
    /// Roll calls published inside this phase (`null` when the phase had none).
    #[serde(default, deserialize_with = "null_list")]
    #[serde(rename = "Votacao", alias = "votacao")]
    pub roll_calls: Vec<RawRollCall>,
}

/// `IniAutorDeputados[]` — one named author deputy. The AR spells these
/// keys camelCase/uppercase, unlike the rest of the record (FR-9 drift).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAuthorDeputy {
    #[serde(rename = "nome")]
    pub name: Maybe,
    #[serde(rename = "GP")]
    pub party_acronym: Maybe,
}

/// `IniAutorGruposParlamentares[]`: `{GP}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAuthorGroup {
    #[serde(rename = "GP")]
    pub party_acronym: Maybe,
}

/// `IniAutorOutros`: an authoring entity that is not a deputy or a group
/// (name plus its published acronym; the AR keys are the serde literals).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAuthorOther {
    #[serde(rename = "nome")]
    pub name: Maybe,
    #[serde(rename = "sigla")]
    pub acronym: Maybe,
}

/// `Links[]`: a published document or page reference.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawLink {
    #[serde(rename = "TituloDocumento")]
    pub document_title: Maybe,
    #[serde(rename = "URL", alias = "Url")]
    pub url: Maybe,
}

/// Trail events in published order. A phase without a name is not an event
/// the AR states, so it is dropped rather than invented.
pub(super) fn events(raw: &RawInitiative) -> Vec<Event> {
    raw.events
        .iter()
        .enumerate()
        .filter_map(|(index, e)| event(e, index))
        .collect()
}

/// One trail event: phase name, stated date, verbatim note.
fn event(raw: &RawEvent, index: usize) -> Option<Event> {
    Some(Event {
        date: date(&raw.phase_date),
        kind: text(&raw.phase)?,
        description: text(&raw.phase_note),
        ordinal: i32::try_from(index).unwrap_or(i32::MAX),
    })
}

/// Authors in published order: named deputies, then groups, then other
/// entities (the AR publishes all three lists separately).
pub(super) fn authors(raw: &RawInitiative) -> Vec<Author> {
    let mut list: Vec<Author> = raw
        .author_deputies
        .iter()
        .filter_map(|a| Some(Author { name: text(&a.name)?, party_acronym: text(&a.party_acronym) }))
        .collect();
    list.extend(
        raw.author_groups
            .iter()
            .filter_map(|g| text(&g.party_acronym).map(|acronym| Author { name: acronym.clone(), party_acronym: Some(acronym) })),
    );
    if let Some(other) = &raw.author_other
        && let Some(name) = text(&other.name)
    {
        list.push(Author { name, party_acronym: text(&other.acronym) });
    }
    list
}

/// The initiative's own AR page, when the payload links one: never guessed.
pub(super) fn page_url(raw: &RawInitiative) -> Option<String> {
    raw.links
        .iter()
        .filter_map(|l| text(&l.url))
        .find(|u| u.contains("DetalheIniciativa.aspx") || u.contains("ID_Ini="))
}

/// Latest stated event date, as far as the AR states one.
pub(super) fn last_event_date(events: &[Event]) -> Option<chrono::NaiveDate> {
    events.iter().filter_map(|e| e.date).max()
}

/// Current state: the AR's own phase value — `IniFase` when published, else
/// the last trail event's phase. Values pass through untranslated (NFR-11).
pub(super) fn state(raw: &RawInitiative, events: &[Event]) -> Option<String> {
    text(&raw.phase).or_else(|| {
        events
            .iter()
            .rev()
            .find(|e| !e.kind.is_empty())
            .map(|e| e.kind.clone())
    })
}
