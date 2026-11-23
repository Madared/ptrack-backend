//! A4 §5 granularity report: the `row_count_detail` jsonb object written
//! beside `row_count` in the dataset transaction and the AC11 skip summary
//! lines. Split from `db::ingest` under the module-directory pattern A2
//! grants; the public path `db::ingest::row_count_detail` is unchanged.
//! Owned by t5.

use serde_json::json;

use crate::db::ingest::DatasetRows;
use crate::domain::{BallotSource, NameKey};

/// The A4 §5 granularity object for `ingestion_freshness.row_count_detail`,
/// written in the same transaction as the rows. `row_count` keeps its
/// primary-entity meaning (t6 and `/meta` depend on it); this object names
/// every table the replace touched, splits ballots by carrier (`roll_call`
/// = a full nominal list was published, `recorded_divergence` = named
/// individuals) and publishes the skip report, so coverage claims are
/// machine-readable instead of rhetorical. The key set is the amendment's.
pub fn row_count_detail(rows: &DatasetRows) -> serde_json::Value {
    match rows {
        DatasetRows::Reference(r) if !r.parties.is_empty() => json!({ "partido": r.parties.len() }),
        DatasetRows::Reference(r) => json!({ "legislatura": r.legislatures.len() }),
        DatasetRows::Deputies(d) => json!({
            "deputado": d.deputies.len(),
            "mandato": d.mandates.len(),
        }),
        DatasetRows::Initiatives(i) => {
            let roll = i
                .ballots
                .iter()
                .filter(|b| b.vote_source == BallotSource::RollCall)
                .count();
            let divergent: Vec<&crate::domain::VoteRecord> = i
                .ballots
                .iter()
                .filter(|b| b.vote_source == BallotSource::RecordedDivergence)
                .collect();
            let by = |key: NameKey| divergent.iter().filter(|b| b.name_key == key).count();
            json!({
                "iniciativa": i.initiatives.len(),
                "iniciativa_event": i.event_count(),
                "votacao": i.roll_calls.len(),
                "votacao_partido": i.party_votes.len(),
                "voto_roll_call": roll,
                "voto_recorded_divergence": divergent.len(),
                "divergence_skipped": i.telemetry.skipped(),
                "resolved_by": {
                    "full_name": by(NameKey::Full),
                    "parliamentary_name": by(NameKey::Parliamentary),
                },
                "skip_reasons": i.telemetry.reasons(),
            })
        }
    }
}

/// A4 §1 skip telemetry for the run summary (AC11): empty for every dataset
/// that does not extract divergers.
pub fn skip_summary_lines(rows: &DatasetRows) -> Vec<String> {
    match rows {
        DatasetRows::Initiatives(i) => i.telemetry.summary_lines(),
        _ => Vec::new(),
    }
}

/// A4.1 §3: the `resolved_by` breakdown line the CLI prints beside the skip
/// lines, so the resolution rate over printed names is visible per run.
pub fn resolution_summary_lines(rows: &DatasetRows) -> Vec<String> {
    let detail = row_count_detail(rows);
    let resolved = &detail["resolved_by"];
    if resolved.is_null() {
        return Vec::new();
    }
    vec![format!(
        "divergers resolved: full_name={}, parliamentary_name={}",
        resolved["full_name"], resolved["parliamentary_name"]
    )]
}
