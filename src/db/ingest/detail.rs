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
/// every table the replace touched. The key set is the amendment's, in the
/// A4 §5 English vocabulary (A5 D2: jsonb keys are our own identifiers, not
/// AR data values, so they are never Portuguese).
pub fn row_count_detail(rows: &DatasetRows) -> serde_json::Value {
    match rows {
        DatasetRows::Reference(r) if !r.parties.is_empty() => json!({ "party": r.parties.len() }),
        DatasetRows::Reference(r) => json!({ "legislature": r.legislatures.len() }),
        DatasetRows::Deputies(d) => json!({
            "deputy": d.deputies.len(),
            "mandate": d.mandates.len(),
        }),
        DatasetRows::Initiatives(i) => initiative_detail(i),
    }
}

/// The initiatives breakdown: every table the replace touched, ballots
/// split by carrier (`roll_call` = a full nominal list was published,
/// `recorded_divergence` = named individuals), the `resolved_by` key split
/// (A4.1 §3) and the skip report - coverage claims machine-readable
/// instead of rhetorical.
fn initiative_detail(i: &crate::db::ingest::InitiativeRows) -> serde_json::Value {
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
        "initiative": i.initiatives.len(),
        "initiative_event": i.event_count(),
        "roll_call": i.roll_calls.len(),
        "party_block_vote": i.party_votes.len(),
        "ballot_roll_call": roll,
        "ballot_recorded_divergence": divergent.len(),
        "divergence_skipped": i.telemetry.skipped(),
        "resolved_by": {
            "full_name": by(NameKey::Full),
            "parliamentary_name": by(NameKey::Parliamentary),
        },
        "skip_reasons": i.telemetry.reasons(),
    })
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
