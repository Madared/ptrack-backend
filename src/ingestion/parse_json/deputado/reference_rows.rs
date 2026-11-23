//! InformacaoBase → `legislatura` + `partido` reference rows, and the shared
//! acronym/sigla coercions the deputy mapping reuses (FR-9). A2 split of the
//! InformacaoBase module.

use crate::db::ingest::ReferenceRows;
use crate::domain::norm::norm;
use crate::domain::{Legislatura, Partido};
use crate::ingestion::parse::roman_to_number;
use crate::ingestion::parse_json::{Maybe, date, note, text};

use super::{InformacaoBase, RawLegislatura};
use crate::ingestion::parse::Target;

/// Reference rows: the legislature the file documents plus its group list.
///
/// `legislatura.id` is the AR's published roman sigla uppercased (`XVII`): the
/// only legislature identifier present in EVERY file family (`IniLeg`,
/// `LegDes`, portal folder title), so mandates and initiatives join it as an
/// opaque passthrough (AD-6) — no lookup table, no reformatting, and the
/// `legislatura.number` int the contract requires comes from the same value.
pub(super) fn rows(base: &InformacaoBase, target: &Target) -> (ReferenceRows, Vec<String>) {
    let mut warnings = Vec::new();
    let legislaturas = match base
        .detalhe_legislatura
        .as_ref()
        .and_then(|d| legislature_row(d, target))
    {
        Some(row) => vec![row],
        None => {
            note(&mut warnings, "InformacaoBase states no usable DetalheLegislatura");
            Vec::new()
        }
    };
    let partidos = base
        .grupos_parlamentares
        .iter()
        .filter_map(|g| party_row(text(&g.sigla), text(&g.nome)))
        .collect();
    (ReferenceRows { legislaturas, partidos }, warnings)
}

/// One `Legislatura` row, numbered from the roman sigla and dated as stated.
fn legislature_row(detail: &RawLegislatura, target: &Target) -> Option<Legislatura> {
    let id = sigla_of(&detail.sigla, target);
    let number = roman_to_number(&id)?;
    Some(Legislatura {
        id,
        number,
        start_date: date(&detail.dtini)?,
        end_date: date(&detail.dtfim),
    })
}

/// Sigla to key a row by: the payload's own value, else the folder's.
pub(super) fn sigla_of(value: &Maybe, target: &Target) -> String {
    text(value)
        .map(|s| norm(&s).to_uppercase())
        .unwrap_or_else(|| norm(&target.legislatura_id).to_uppercase())
}

/// `Partido` from a published acronym; id = normalized acronym (schema rule).
pub(super) fn party_row(sigla: Option<String>, name: Option<String>) -> Option<Partido> {
    let acronym = sigla.map(|s| norm(&s).to_uppercase()).filter(|a| !a.is_empty())?;
    Some(Partido {
        name: name.unwrap_or_else(|| acronym.clone()),
        id: acronym.to_lowercase(),
        acronym,
    })
}
