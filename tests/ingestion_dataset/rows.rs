//! Dataset row builders: the exact shapes `ingestion::parse` produces for the
//! current legislature, so the gated suite drives the real write path.

use ptrack_backend::db::ingest;
use ptrack_backend::domain::{
    Deputado, DeputadoMandate, Event, Initiative, Legislatura, Partido, PartyRef, RollCallVote,
    VoteKind, VoteRecord,
};
use ptrack_backend::ingestion::Dataset;
use ptrack_backend::ingestion::dataset_current::Prepared;
use ptrack_backend::ingestion::parse::Target;

use super::scratch::{EXPORT, PAGE};

pub fn target() -> Target {
    Target { legislatura_id: "XVII".into(), page_url: PAGE.into() }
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

pub fn legislatura() -> Legislatura {
    Legislatura { id: "XVII".into(), number: 17, start_date: "2025-06-03".parse().unwrap(), end_date: None }
}

pub fn partido() -> Partido {
    Partido { id: "ps".into(), acronym: "PS".into(), name: "Partido Socialista".into() }
}

pub fn reference() -> ingest::DatasetRows {
    ingest::DatasetRows::Reference(ingest::ReferenceRows {
        legislaturas: vec![legislatura()],
        partidos: vec![partido()],
    })
}

pub fn deputies() -> ingest::DatasetRows {
    ingest::DatasetRows::Deputies(ingest::DeputiesRows {
        deputados: vec![ingest::DeputadoRow {
            person: Deputado { id: "d-1".into(), name: "Maria Silva".into() },
            source_url: Some(PAGE.into()),
        }],
        mandates: vec![DeputadoMandate {
            deputado_id: "d-1".into(),
            name: "Maria Silva".into(),
            party: Some(PartyRef { id: "ps".into(), acronym: "PS".into() }),
            constituency: Some("Lisboa".into()),
            legislatura_id: "XVII".into(),
        }],
        closure: ingest::ReferenceRows { legislaturas: vec![legislatura()], partidos: vec![partido()] },
    })
}

/// `with_ballot` selects the two payload shapes A3 distinguishes: roll calls
/// with only party blocks, and a payload that also states one deputy ballot.
pub fn initiatives(with_ballot: bool) -> ingest::DatasetRows {
    let mut rows = ingest::InitiativeRows {
        iniciativas: vec![initiative()],
        votacoes: vec![roll_call()],
        votos: vec![],
        party_votes: vec![
            party_block(VoteKind::Other, "PS", Some("A Favor")),
            party_block(VoteKind::Against, "PCP", None),
        ],
        closure: vec![legislatura()],
    };
    if with_ballot {
        rows.votos.push(VoteRecord {
            votacao_id: "190001".into(),
            deputado_id: "d-1".into(),
            vote: VoteKind::Favorable,
            raw_vote: None,
            party_acronym: Some("PS".into()),
        });
    }
    ingest::DatasetRows::Initiatives(rows)
}

/// Same rows, with a ballot whose deputy does not exist: the FK failure the
/// all-or-nothing test needs.
pub fn initiatives_dangling() -> ingest::DatasetRows {
    let mut rows = initiatives(true);
    if let ingest::DatasetRows::Initiatives(data) = &mut rows {
        data.votos.get_mut(0).unwrap().deputado_id = "does-not-exist".into();
    }
    rows
}

pub fn initiatives_empty() -> ingest::DatasetRows {
    ingest::DatasetRows::Initiatives(ingest::InitiativeRows::default())
}

fn initiative() -> Initiative {
    Initiative {
        id: "900001".into(),
        legislatura_id: "XVII".into(),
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
            iniciativa_id: "900001".into(),
            legislatura_id: "XVII".into(),
            vote_date: "2026-03-10".parse().unwrap(),
            title: Some("Votação na generalidade".into()),
            result: Some("Aprovado".into()),
            source_url: Some("https://debates.parlamento.pt/catalogo/x".into()),
        },
        outcome: ingest::VoteOutcome {
            unanime: Some(true),
            meeting: Some("27".into()),
            meeting_type: Some("RP".into()),
            publication: Some("DAR I série n.º 48 de 2026-03-10".into()),
            outcome_raw: Some("Aprovado".into()),
        },
    }
}

fn party_block(vote: VoteKind, party: &str, raw: Option<&str>) -> ingest::PartyVoteRow {
    ingest::PartyVoteRow {
        votacao_id: "190001".into(),
        party_key: party.into(),
        vote,
        raw_vote: raw.map(str::to_string),
        member_count: None,
    }
}
