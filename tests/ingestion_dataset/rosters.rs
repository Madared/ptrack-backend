//! Two-era roster fixtures (t6b, tech-lead ruling A6): the same person as two
//! legislatures' rosters published them. Split out of `rows` because the
//! per-legislature name table needs a second era, and the suite's file-size
//! gate does not allow growing `rows` past 200 lines.

use ptrack_backend::db::ingest;
use ptrack_backend::domain::{Deputy, DeputyMandate, Legislature, PartyRef};
use ptrack_backend::ingestion::Dataset;
use ptrack_backend::ingestion::dataset_current::Prepared;
use ptrack_backend::ingestion::parse::Target;

use super::rows::party_row;
use super::scratch::{EXPORT, PAGE};

/// A `deputados` replace keyed to another legislature (t6b's two-era cases).
pub fn prepared_in(dataset: Dataset, rows: ingest::DatasetRows, legislature: &str) -> Prepared {
    Prepared {
        dataset,
        rows,
        target: Target { legislature_id: legislature.into(), page_url: PAGE.into() },
        warnings: vec![],
        export_url: EXPORT.into(),
        files: 1,
    }
}

/// One era's legislature row. The number is stated per era rather than derived
/// from the label's length, so the fixture says what it means (XVI is 16, and
/// an II fixture stays 2).
pub fn legislature_of(label: &str) -> Legislature {
    Legislature {
        id: label.into(),
        number: match label {
            "II" => 2,
            "XVI" => 16,
            "XVII" => 17,
            other => panic!("no legislature number known for {other}"),
        },
        start_date: "1995-10-25".parse().unwrap(),
        end_date: None,
    }
}

/// One person as one era's roster published them, with or without a second
/// (parliamentary) spelling.
pub fn entry(id: &str, name: &str, legislature: &str, short: Option<&str>) -> ingest::DeputyRow {
    ingest::DeputyRow {
        person: Deputy { id: id.into(), name: name.into() },
        legislature_id: legislature.into(),
        source_url: Some(PAGE.into()),
        short_name: short.map(str::to_string),
        short_name_source: short.map(|_| "informacao_base".into()),
    }
}

/// A whole era's roster: persons, their mandates in that legislature, and the
/// reference rows its foreign keys need.
pub fn roster_of(legislature: &str, entries: &[ingest::DeputyRow]) -> ingest::DatasetRows {
    let mandates = entries
        .iter()
        .map(|d| DeputyMandate {
            deputy_id: d.person.id.clone(),
            name: d.person.name.clone(),
            party: Some(PartyRef { id: "ps".into(), acronym: "PS".into() }),
            constituency: Some("Lisboa".into()),
            legislature_id: legislature.into(),
        })
        .collect();
    let closure = ingest::ReferenceRows {
        legislatures: vec![legislature_of(legislature)],
        parties: vec![party_row()],
    };
    ingest::DatasetRows::Deputies(ingest::DeputiesRows { deputies: entries.to_vec(), mandates, closure })
}
