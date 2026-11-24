//! Trail records of one iniciativa: `IniEventos[]` phases, the published
//! author lists and the document links (contract §5.6/§5.7). Split from the
//! Iniciativas DTO file under tech-lead ruling A2.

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
    pub fase: Maybe,
    pub data_fase: Maybe,
    pub obs_fase: Maybe,
    /// Roll calls published inside this phase (`null` when the phase had none).
    #[serde(default, deserialize_with = "null_list")]
    #[serde(rename = "Votacao", alias = "votacao")]
    pub roll_calls: Vec<RawRollCall>,
}

/// `IniAutorDeputados[]`: `{GP, idCadastro, nome}` — the AR spells these
/// keys camelCase/uppercase, unlike the rest of the record (FR-9 drift).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAuthorDeputy {
    pub nome: Maybe,
    #[serde(rename = "GP")]
    pub gp: Maybe,
}

/// `IniAutorGruposParlamentares[]`: `{GP}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAuthorGroup {
    #[serde(rename = "GP")]
    pub gp: Maybe,
}

/// `IniAutorOutros`: `{nome, sigla, iniAutorComissao}`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawAuthorOther {
    pub nome: Maybe,
    pub sigla: Maybe,
}

/// `Links[]`: a published document or page reference.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawLink {
    pub titulo_documento: Maybe,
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
        date: date(&raw.data_fase),
        kind: text(&raw.fase)?,
        description: text(&raw.obs_fase),
        ordinal: i32::try_from(index).unwrap_or(i32::MAX),
    })
}

/// Authors in published order: named deputies, then groups, then other
/// entities (the AR publishes all three lists separately).
pub(super) fn authors(raw: &RawInitiative) -> Vec<Author> {
    let mut list: Vec<Author> = raw
        .author_deputies
        .iter()
        .filter_map(|a| Some(Author { name: text(&a.nome)?, party_acronym: text(&a.gp) }))
        .collect();
    list.extend(
        raw.author_groups
            .iter()
            .filter_map(|g| text(&g.gp).map(|sigla| Author { name: sigla.clone(), party_acronym: Some(sigla) })),
    );
    if let Some(other) = &raw.author_other
        && let Some(name) = text(&other.nome)
    {
        list.push(Author { name, party_acronym: text(&other.sigla) });
    }
    list
}

/// The iniciativa's own AR page, when the payload links one: never guessed.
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
    text(&raw.ini_fase).or_else(|| {
        events
            .iter()
            .rev()
            .find(|e| !e.kind.is_empty())
            .map(|e| e.kind.clone())
    })
}
