//! One legislature's result before it becomes a report row: the failure
//! shapes (status + reason) and the measured verdict (summary document,
//! discrepancies, notes), plus the conversion into [`CheckReport`].

use chrono::Utc;

use crate::db::quality;
use crate::crosscheck::compare;
use crate::crosscheck::report::CheckReport;
use crate::crosscheck::sources::SourceVote;
use crate::crosscheck::{compare::Verdict, SOURCE_NAME};

/// One legislature's result before it becomes a report row.
pub struct Outcome {
    legislature_id: String,
    roll_call_id: String,
    initiative_id: String,
    status: String,
    source_url: String,
    ar_source_url: String,
    our_summary: serde_json::Value,
    discrepancies: Vec<String>,
    notes: Vec<String>,
}

impl Outcome {
    /// A status-only outcome: nothing was comparable, and why.
    pub fn failed(legislature_id: &str, status: &str, reason: String) -> Outcome {
        Outcome {
            legislature_id: legislature_id.to_string(),
            roll_call_id: String::new(),
            initiative_id: String::new(),
            status: status.to_string(),
            source_url: String::new(),
            ar_source_url: String::new(),
            our_summary: serde_json::json!({ "reason": reason }),
            discrepancies: Vec::new(),
            notes: vec![reason],
        }
    }

    /// A measured outcome, with the summary the log and `--json` publish.
    pub fn verdict(
        legislature_id: &str,
        candidate: &quality::Candidate,
        vote: &SourceVote,
        verdict: Verdict,
        block_rows: usize,
        ballot_rows: usize,
    ) -> Outcome {
        Outcome {
            legislature_id: legislature_id.to_string(),
            roll_call_id: candidate.roll_call_id.clone(),
            initiative_id: candidate.initiative_id.clone(),
            status: verdict.status.to_string(),
            source_url: vote.url.clone(),
            ar_source_url: candidate.ar_source_url.clone().unwrap_or_default(),
            our_summary: summary(candidate, &verdict, block_rows, ballot_rows),
            discrepancies: verdict.discrepancies.iter().map(compare::Discrepancy::line).collect(),
            notes: verdict.notes,
        }
    }

    /// The report this outcome publishes.
    pub fn into_report(self) -> CheckReport {
        CheckReport {
            legislature_id: self.legislature_id,
            roll_call_id: self.roll_call_id,
            initiative_id: self.initiative_id,
            status: self.status,
            source_name: SOURCE_NAME.to_string(),
            source_url: self.source_url,
            ar_source_url: self.ar_source_url,
            our_summary: self.our_summary,
            discrepancies: self.discrepancies,
            notes: self.notes,
            checked_at: Utc::now(),
            cached: false,
        }
    }
}

/// The `our_summary` document: both sides' counts, the spot-checks and the
/// audit fields the log row needs to be readable without re-running (A4 §8).
fn summary(
    candidate: &quality::Candidate,
    verdict: &Verdict,
    block_rows: usize,
    ballot_rows: usize,
) -> serde_json::Value {
    serde_json::json!({
        "initiative_id": candidate.initiative_id,
        "vote_date": candidate.vote_date.to_string(),
        "result": candidate.result,
        "ar_source_url": candidate.ar_source_url,
        "blocks": verdict.our_blocks,
        "ballots": verdict.our_ballots,
        "source_blocks": verdict.source_blocks,
        "source_people": verdict.source_people,
        "spot_checks": verdict.spot_checks,
        "group_rows": block_rows,
        "ballot_rows": ballot_rows,
    })
}
