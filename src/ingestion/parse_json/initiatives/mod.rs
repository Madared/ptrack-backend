//! Iniciativas export parsing (FR-9): the bare JSON array the AR serves as
//! `text/plain` for the current legislature. Trail events, authors and links
//! are mapped in [`trail`]; roll calls, party blocks and ballots in
//! [`super::vote`]. A2 split: DTO + orchestration here.

use serde::Deserialize;

use super::{Maybe, body_of, date, null_list, opaque, root, text};
use crate::db::ingest::InitiativeRows;
use crate::domain::{Initiative, Legislature};
use crate::ingestion::Source;
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::parse::roman_to_number;
use crate::ingestion::parse::{Payload, Target};
use crate::ingestion::parse_json::vote;
use crate::ingestion::IngestError;
use trail::{authors, events, last_event_date, page_url, state};

pub(crate) mod trail;

/// One `Iniciativas<Leg>_json.txt` record: only the fields the domain model
/// consumes are held; every other published key stays in `raw_fetch` (FR-8).
/// A5 §B: the holding identifiers are English, the AR spellings live only in
/// the serde wire literals below (container `rename_all` is overridden per
/// field because the AR prefixes the keys it publishes).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawInitiative {
    #[serde(rename = "IniId")]
    pub initiative_id: Maybe,
    /// Legislature label as published (`XVII`).
    #[serde(rename = "IniLeg")]
    pub legislature_id: Maybe,
    /// Official number without the legislature (`12`).
    #[serde(rename = "IniNr")]
    pub number: Maybe,
    /// Title; the export sometimes spells the key camelCase (FR-9 drift).
    #[serde(rename = "IniTitulo", alias = "iniTitulo")]
    pub title: Maybe,
    /// Printed type, e.g. `Proposta de Lei`.
    #[serde(rename = "IniDescTipo")]
    pub type_description: Maybe,
    /// Coded type, e.g. `P`.
    #[serde(rename = "IniTipo")]
    pub kind: Maybe,
    /// Current procedural phase, when the export states one.
    #[serde(rename = "IniFase")]
    pub phase: Maybe,
    #[serde(rename = "IniEpigrafe")]
    pub epigraph: Maybe,
    /// Session start the export states for its legislature.
    #[serde(rename = "DataInicioleg")]
    pub legislature_start: Maybe,
    #[serde(rename = "IniEventos")]
    #[serde(default, deserialize_with = "null_list")]
    pub events: Vec<trail::RawEvent>,
    #[serde(default, deserialize_with = "null_list")]
    #[serde(rename = "IniAutorDeputados")]
    pub author_deputies: Vec<trail::RawAuthorDeputy>,
    #[serde(default, deserialize_with = "null_list")]
    #[serde(rename = "IniAutorGruposParlamentares")]
    pub author_groups: Vec<trail::RawAuthorGroup>,
    #[serde(rename = "IniAutorOutros")]
    pub author_other: Option<trail::RawAuthorOther>,
    /// Document links; one of them is the public initiative page.
    #[serde(default, deserialize_with = "null_list")]
    pub links: Vec<trail::RawLink>,
}

/// `initiatives` rows from the Iniciativas payload. `index` resolves the
/// named divergers A4 extracts from `detalhe` (A4 §3; empty index = every
/// diverger is logged, never guessed).
pub fn initiatives(
    payloads: &[Payload],
    target: &Target,
    index: &DeputyIndex,
) -> Result<(InitiativeRows, Vec<String>), IngestError> {
    let payload = body_of(payloads, Source::Initiatives).ok_or_else(|| {
        IngestError::Parse("no Iniciativas payload was fetched for this dataset".into())
    })?;
    let parsed: Vec<RawInitiative> = root(&payload.text)?;
    let mut rows = InitiativeRows::default();
    let mut warnings = Vec::new();
    for raw in &parsed {
        match initiative(raw, target) {
            Some(initiative) => rows.initiatives.push(initiative),
            None => warnings.push(format!(
                "initiative {} skipped: the payload states no title",
                opaque(&raw.initiative_id).unwrap_or_default()
            )),
        }
        vote::roll_calls(raw, target, index, &mut rows, &mut warnings);
        seed_closure(&mut rows, raw, target);
    }
    Ok((rows, warnings))
}

/// One initiative with its authors and trail, dated as far as the AR states.
/// A record without a published title is skipped: `initiatives.title` is
/// NOT NULL and the contract never shows an invented title (NFR-11).
fn initiative(raw: &RawInitiative, target: &Target) -> Option<Initiative> {
    let id = opaque(&raw.initiative_id)?;
    let title = text(&raw.title)
        .or_else(|| text(&raw.epigraph))
        .filter(|t| !t.is_empty())?;
    let trail = events(raw);
    Some(Initiative {
        id,
        legislature_id: text(&raw.legislature_id).unwrap_or_else(|| target.legislature_id.clone()),
        title,
        number: official_number(raw),
        tipo: text(&raw.type_description).or_else(|| text(&raw.kind)).unwrap_or_default(),
        estado: state(raw, &trail),
        last_event_date: last_event_date(&trail),
        // The payload's own page link when published, else the stable portal
        // listing page: a rotating token URL would expire in the API (§5.6).
        source_url: page_url(raw).or_else(|| Some(target.page_url.clone())),
        authors: authors(raw),
        events: trail,
    })
}

/// The `12/XVII` spelling the contract searches on (FR-30), built from the
/// two parts the AR publishes.
fn official_number(raw: &RawInitiative) -> Option<String> {
    let nr = text(&raw.number)?;
    let leg = text(&raw.legislature_id)?;
    Some(format!("{nr}/{leg}"))
}

/// FK closure the export states itself: the AR names and dates its own
/// legislature on every record, so a standalone `--dataset iniciativas` run
/// can create the row `initiatives.legislature_id` needs. `DataFimleg` is a
/// session boundary, not a legislature end date, so `end_date` stays NULL —
/// only the reference dataset may state one (A3: publish what is stated).
fn seed_closure(rows: &mut InitiativeRows, raw: &RawInitiative, target: &Target) {
    if !rows.closure.is_empty() {
        return;
    }
    let Some(declared) = declared_legislature(raw, target) else { return };
    rows.closure.push(declared);
}

/// The legislature row the export itself states, when it states both a
/// readable number and a start date.
fn declared_legislature(raw: &RawInitiative, target: &Target) -> Option<Legislature> {
    let id = text(&raw.legislature_id).unwrap_or_else(|| target.legislature_id.clone());
    let number = roman_to_number(&id)?;
    let start_date = date(&raw.legislature_start)?;
    Some(Legislature { id, number, start_date, end_date: None })
}
