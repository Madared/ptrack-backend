//! Dataset row builders: the exact shapes `ingestion::parse` produces for the
//! current legislature, so the gated suite drives the real write path.

use ptrack_backend::db::ingest;
use ptrack_backend::domain::{
    Deputy, DeputyMandate, Event, Initiative, Legislature, Party, PartyRef, RollCallVote,
    VoteKind, VoteRecord,
};
use ptrack_backend::ingestion::Dataset;
use ptrack_backend::ingestion::dataset_current::Prepared;
use ptrack_backend::ingestion::parse::Target;

use super::scratch::{EXPORT, PAGE};

pub fn target() -> Target {
    Target { legislature_id: "XVII".into(), page_url: PAGE.into() }
}

pub fn prepared(dataset: Dataset, rows: ingest::DatasetRows) -> Prepared {
    Prepared {
        dataset,
        rows,
        target: target(),
        warnings: vec![],
        export_url: EXPORT.into(),
        files: 1,
    }
}

pub fn legislature_row() -> Legislature {
    Legislature { id: "XVII".into(), number: 17, start_date: "2025-06-03".parse().unwrap(), end_date: None }
}

pub fn party_row() -> Party {
    Party { id: "ps".into(), acronym: "PS".into(), name: "Partido Socialista".into() }
}

pub fn reference() -> ingest::DatasetRows {
    ingest::DatasetRows::Reference(ingest::ReferenceRows {
        legislatures: vec![legislature_row()],
        parties: vec![party_row()],
    })
}

pub fn deputies() -> ingest::DatasetRows {
    ingest::DatasetRows::Deputies(ingest::DeputiesRows {
        deputies: vec![ingest::DeputyRow {
            person: Deputy { id: "d-1".into(), name: "Maria Silva".into() },
            legislature_id: "XVII".into(),
            source_url: Some(PAGE.into()),
            short_name: Some("Maria Almeida Silva".into()),
            short_name_source: Some("informacao_base".into()),
        }],
        mandates: vec![DeputyMandate {
            deputy_id: "d-1".into(),
            name: "Maria Silva".into(),
            party: Some(PartyRef { id: "ps".into(), acronym: "PS".into() }),
            constituency: Some("Lisboa".into()),
            legislature_id: "XVII".into(),
        }],
        closure: ingest::ReferenceRows { legislatures: vec![legislature_row()], parties: vec![party_row()] },
    })
}

/// `with_ballot` selects the two payload shapes A3 distinguishes: roll calls
/// with only party blocks, and a payload that also states one deputy ballot.
pub fn initiatives(with_ballot: bool) -> ingest::DatasetRows {
    let mut rows = ingest::InitiativeRows {
        initiatives: vec![initiative()],
        roll_calls: vec![roll_call()],
        ballots: vec![],
        telemetry: ingest::SkipTelemetry::default(),
        party_votes: vec![
            party_block(VoteKind::Other, "PS", Some("Votos emitidos")),
            party_block(VoteKind::Against, "PCP", None),
        ],
        closure: vec![legislature_row()],
    };
    if with_ballot {
        rows.ballots.push(VoteRecord {
            roll_call_id: "190001".into(),
            deputy_id: "d-1".into(),
            vote: VoteKind::Favorable,
            raw_vote: None,
            party_acronym: Some("PS".into()),
            vote_source: ptrack_backend::domain::BallotSource::RollCall,
            provenance: None,
            name_key: ptrack_backend::domain::NameKey::Full,
        });
    }
    ingest::DatasetRows::Initiatives(rows)
}

/// Same rows, with a ballot whose deputy does not exist: the FK failure the
/// all-or-nothing test needs.
pub fn initiatives_dangling() -> ingest::DatasetRows {
    let mut rows = initiatives(true);
    if let ingest::DatasetRows::Initiatives(data) = &mut rows {
        data.ballots.get_mut(0).unwrap().deputy_id = "does-not-exist".into();
    }
    rows
}

pub fn initiatives_empty() -> ingest::DatasetRows {
    ingest::DatasetRows::Initiatives(ingest::InitiativeRows::default())
}

fn initiative() -> Initiative {
    Initiative {
        id: "900001".into(),
        legislature_id: "XVII".into(),
        title: "Aprova medidas de proteção dos consumidores".into(),
        number: Some("12/XVII".into()),
        tipo: "Projeto de Lei".into(),
        estado: Some("Publicação".into()),
        last_event_date: Some("2026-03-10".parse().unwrap()),
        source_url: Some(PAGE.into()),
        authors: vec![],
        events: vec![Event {
            date: Some("2026-03-10".parse().unwrap()),
            kind: "Votação na generalidade".into(),
            description: None,
            ordinal: 1,
        }],
    }
}

fn roll_call() -> ingest::RollCallRow {
    ingest::RollCallRow {
        vote: RollCallVote {
            id: "190001".into(),
            initiative_id: "900001".into(),
            legislature_id: "XVII".into(),
            vote_date: "2026-03-10".parse().unwrap(),
            title: Some("Votação na generalidade".into()),
            result: Some("Aprovado".into()),
            source_url: Some("https://debates.parlamento.pt/catalogo/x".into()),
        },
        outcome: ingest::VoteOutcome {
            unanimous: Some(true),
            meeting: Some("27".into()),
            meeting_type: Some("RP".into()),
            publication: Some("DAR I série n.º 48 de 2026-03-10".into()),
            outcome_raw: Some("Aprovado".into()),
        },
    }
}

fn party_block(vote: VoteKind, party: &str, raw: Option<&str>) -> ingest::PartyVoteRow {
    ingest::PartyVoteRow {
        roll_call_id: "190001".into(),
        party_acronym: party.into(),
        vote,
        raw_vote: raw.map(str::to_string),
        member_count: None,
    }
}

/// The A4 shape: the same replace with one full-nominal ballot AND one
/// printed diverger on a second roll call — provenance set, vote_source
/// `recorded_divergence`, and one skip counted for the run summary.
pub fn initiatives_diverging() -> ingest::DatasetRows {
    let mut base = match initiatives(true) {
        ingest::DatasetRows::Initiatives(r) => r,
        _ => panic!(),
    };
    let mut second = roll_call();
    second.vote.id = "190004".into();
    base.roll_calls.push(second);
    base.ballots.push(VoteRecord {
        roll_call_id: "190004".into(),
        deputy_id: "d-1".into(),
        vote: VoteKind::Against,
        raw_vote: None,
        party_acronym: Some("PS".into()),
        vote_source: ptrack_backend::domain::BallotSource::RecordedDivergence,
        provenance: Some("Maria Silva (PS) under \"Contra\"".into()),
        name_key: ptrack_backend::domain::NameKey::Parliamentary,
    });
    base.telemetry.skip(ingest::SkipTelemetry::UNKNOWN_DEPUTY, "Ninguém (PS)");
    ingest::DatasetRows::Initiatives(base)
}
