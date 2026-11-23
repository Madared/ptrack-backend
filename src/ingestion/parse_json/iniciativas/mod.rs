//! Iniciativas export parsing (FR-9): the bare JSON array the AR serves as
//! `text/plain` for the current legislature. Trail events, authors and links
//! are mapped in [`trail`]; roll calls, party blocks and ballots in
//! [`super::vote`]. A2 split: DTO + orchestration here.

use serde::Deserialize;

use super::{Maybe, body_of, date, null_list, opaque, root, text};
use crate::db::ingest::InitiativeRows;
use crate::domain::{Initiative, Legislatura};
use crate::ingestion::Source;
use crate::ingestion::parse::{Payload, Target, roman_to_number};
use crate::ingestion::IngestError;
use crate::ingestion::parse_json::vote;
use trail::{authors, events, last_event_date, page_url, state};

pub(crate) mod trail;

/// One `Iniciativas<Leg>_json.txt` record: only the fields the domain model
/// consumes are named; every other published key stays in `raw_fetch` (FR-8).
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct RawIniciativa {
    pub ini_id: Maybe,
    /// Legislature sigla as published (`XVII`).
    pub ini_leg: Maybe,
    /// Official number without the legislature (`12`).
    pub ini_nr: Maybe,
    /// Title; the export sometimes spells the key camelCase (FR-9 drift).
    #[serde(alias = "iniTitulo")]
    pub ini_titulo: Maybe,
    /// Printed type, e.g. `Proposta de Lei`.
    pub ini_desc_tipo: Maybe,
    /// Coded type, e.g. `P`.
    pub ini_tipo: Maybe,
    /// Current procedural phase, when the export states one.
    pub ini_fase: Maybe,
    pub ini_epigrafe: Maybe,
    /// Session start the export states for its legislature.
    pub data_inicioleg: Maybe,
    #[serde(default, deserialize_with = "null_list")]
    pub ini_eventos: Vec<trail::RawEvent>,
    #[serde(default, deserialize_with = "null_list")]
    pub ini_autor_deputados: Vec<trail::RawAuthorDeputy>,
    #[serde(default, deserialize_with = "null_list")]
    pub ini_autor_grupos_parlamentares: Vec<trail::RawAuthorGroup>,
    pub ini_autor_outros: Option<trail::RawAuthorOther>,
    /// Document links; one of them is the public iniciativa page.
    #[serde(default, deserialize_with = "null_list")]
    pub links: Vec<trail::RawLink>,
}

/// `iniciativas` rows from the Iniciativas payload.
pub fn initiatives(payloads: &[Payload], target: &Target) -> Result<(InitiativeRows, Vec<String>), IngestError> {
    let payload = body_of(payloads, Source::Iniciativas).ok_or_else(|| {
        IngestError::Parse("no Iniciativas payload was fetched for this dataset".into())
    })?;
    let parsed: Vec<RawIniciativa> = root(&payload.text)?;
    let mut rows = InitiativeRows::default();
    let mut warnings = Vec::new();
    for raw in &parsed {
        match initiative(raw, target) {
            Some(initiative) => rows.iniciativas.push(initiative),
            None => warnings.push(format!(
                "iniciativa {} skipped: the payload states no title",
                opaque(&raw.ini_id).unwrap_or_default()
            )),
        }
        vote::roll_calls(raw, target, &mut rows, &mut warnings);
        seed_closure(&mut rows, raw, target);
    }
    Ok((rows, warnings))
}

/// One initiative with its authors and trail, dated as far as the AR states.
/// A record without a published title is skipped: `iniciativa.title` is
/// NOT NULL and the contract never shows an invented title (NFR-11).
fn initiative(raw: &RawIniciativa, target: &Target) -> Option<Initiative> {
    let id = opaque(&raw.ini_id)?;
    let title = text(&raw.ini_titulo)
        .or_else(|| text(&raw.ini_epigrafe))
        .filter(|t| !t.is_empty())?;
    let trail = events(raw);
    Some(Initiative {
        id,
        legislatura_id: text(&raw.ini_leg).unwrap_or_else(|| target.legislatura_id.clone()),
        title,
        number: official_number(raw),
        tipo: text(&raw.ini_desc_tipo).or_else(|| text(&raw.ini_tipo)).unwrap_or_default(),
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
fn official_number(raw: &RawIniciativa) -> Option<String> {
    let nr = text(&raw.ini_nr)?;
    let leg = text(&raw.ini_leg)?;
    Some(format!("{nr}/{leg}"))
}

/// FK closure the export states itself: the AR names and dates its own
/// legislature on every record, so a standalone `--dataset iniciativas` run
/// can create the row `iniciativa.legislatura_id` needs. `DataFimleg` is a
/// session boundary, not a legislature end date, so `end_date` stays NULL —
/// only the reference dataset may state one (A3: publish what is stated).
fn seed_closure(rows: &mut InitiativeRows, raw: &RawIniciativa, target: &Target) {
    if !rows.closure.is_empty() {
        return;
    }
    let Some(declared) = declared_legislatura(raw, target) else { return };
    rows.closure.push(declared);
}

/// The legislature row the export itself states, when it states both a
/// readable number and a start date.
fn declared_legislatura(raw: &RawIniciativa, target: &Target) -> Option<Legislatura> {
    let id = text(&raw.ini_leg).unwrap_or_else(|| target.legislatura_id.clone());
    let number = roman_to_number(&id)?;
    let start_date = date(&raw.data_inicioleg)?;
    Some(Legislatura { id, number, start_date, end_date: None })
}
