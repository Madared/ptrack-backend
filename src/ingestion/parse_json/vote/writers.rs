//! Row writers for one roll call (A3/A4/A4.1): the roll-call row with its
//! published outcome columns, its party blocks, its stated nominal ballots
//! and the gate that lets the printed divergers run only when no nominal
//! list was published (A4.1 §6: the same event never mixes carriers).
//! Split from `vote/mod.rs`/`vote/blocks.rs` under the nested-split rule A2
//! pre-approves inside `parse_json/*`; the public path stays
//! `vote::roll_calls`. Owned by t5.

use chrono::NaiveDate;

use super::blocks::{Classified, Item, classify};
use super::divergers::diverger_rows;
use super::{RawPublication, RawRollCall};
use crate::db::ingest::{InitiativeRows, PartyVoteRow, RollCallRow, VoteOutcome};
use crate::domain::norm::norm;
use crate::domain::{RollCallVote, VoteKind, VoteRecord};
use crate::ingestion::deputy_index::DeputyIndex;
use crate::ingestion::parse::Target;
use crate::ingestion::parse_json::{Maybe, flag, note, opaque, text};

/// The AR's spelling of "this group was not present" in `ausencias`.
const ABSENT_LABEL: &str = "Ausente";

/// The fixed per-initiative inputs one roll-call row is keyed to.
pub(super) struct RollCallCtx<'a> {
    pub initiative_id: &'a str,
    pub legislature_id: &'a str,
    pub target: &'a Target,
    pub index: &'a DeputyIndex,
}

/// Write one published `Votacao[]` entry: the roll-call row, its party
/// blocks, its nominal ballots where the payload states them and its
/// recorded divergers otherwise. Undated or id-less entries are skipped
/// with a warning — `vote_date` and the PK are NOT NULL and never guessed.
pub(super) fn one_roll_call(
    event: &crate::ingestion::parse_json::initiatives::trail::RawEvent,
    vote: &RawRollCall,
    ctx: &RollCallCtx<'_>,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    let Some(vote_date) = vote_date(&vote.stated_date, &event.phase_date) else {
        note(warnings, "roll call states no date, and neither does its event: skipped");
        return;
    };
    let Some(roll_call_id) = opaque(&vote.identifier) else {
        note(warnings, "roll call without an id: skipped");
        return;
    };
    let result = text(&vote.result);
    let classified = classify(&text(&vote.detail_html));
    rows.roll_calls.push(row_of(&roll_call_id, vote_date, vote, result, ctx));
    publish_ballots(&roll_call_id, &classified, vote, ctx, rows, warnings);
}

/// The deputy-level side of one roll call, in carrier order: group blocks,
/// then a stated nominal list, then - only when no list was stated - the
/// printed divergers (A4.1 §6: no double-counting of one deputy).
fn publish_ballots(
    roll_call_id: &str,
    classified: &Classified,
    vote: &RawRollCall,
    ctx: &RollCallCtx<'_>,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    blocks_of(roll_call_id, &classified.items, vote, rows, warnings);
    let before = rows.ballots.len();
    ballots_of(roll_call_id, vote, rows);
    diverger_rows(roll_call_id, ctx.legislature_id, classified, ctx.index, rows.ballots.len() > before, rows);
}

/// One `roll_calls` row with its published outcome columns (A3).
fn row_of(
    roll_call_id: &str,
    vote_date: NaiveDate,
    vote: &RawRollCall,
    result: Option<String>,
    ctx: &RollCallCtx<'_>,
) -> RollCallRow {
    RollCallRow {
        vote: RollCallVote {
            id: roll_call_id.to_string(),
            initiative_id: ctx.initiative_id.to_string(),
            legislature_id: ctx.legislature_id.to_string(),
            vote_date,
            title: text(&vote.description),
            result: result.clone(),
            source_url: stated_source_url(vote, ctx.target),
        },
        outcome: VoteOutcome {
            unanimous: flag(&vote.unanimous),
            meeting: text(&vote.meeting),
            meeting_type: text(&vote.meeting_type),
            publication: publication_of(&vote.publication),
            outcome_raw: result,
        },
    }
}

/// The roll call's own date, else its parent event's date (A3: `vote_date`
/// is NOT NULL and a roll call is never dated by guesswork).
fn vote_date(stated: &Maybe, fallback: &Maybe) -> Option<NaiveDate> {
    crate::ingestion::parse_json::date(stated).or_else(|| crate::ingestion::parse_json::date(fallback))
}

/// The roll call's gazette URL when published, else the stable portal page
/// (never a rotating token URL, which would expire — §5.6).
fn stated_source_url(vote: &RawRollCall, target: &Target) -> Option<String> {
    Some(
        vote.publication
            .first()
            .and_then(|p| text(&p.gazette_url))
            .unwrap_or_else(|| target.page_url.clone()),
    )
}

/// Compact gazette reference (`publication`): the join key for attaching
/// later ballot carriers to a known roll call.
fn publication_of(items: &[RawPublication]) -> Option<String> {
    let rendered: Vec<String> = items
        .iter()
        .filter_map(|p| {
            let series = text(&p.series)?;
            let issue = text(&p.issue).unwrap_or_default();
            let published = text(&p.published).unwrap_or_default();
            Some(format!("{series} n.\u{ba} {issue} de {published}"))
        })
        .collect();
    (!rendered.is_empty()).then(|| rendered.join("; "))
}

/// Party block rows: the classified group items plus the `ausencias` list.
/// Group data stays group data (A3): never expanded into ballots.
fn blocks_of(
    roll_call_id: &str,
    items: &[Item],
    vote: &RawRollCall,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    for item in items {
        let Item::Group { label, acronym, count } = item else { continue };
        let (kind, raw) = VoteKind::from_raw(label);
        if kind == VoteKind::Other {
            note(warnings, &format!("unmapped AR block label: {}", norm(label)));
        }
        rows.party_votes.push(PartyVoteRow {
            roll_call_id: roll_call_id.to_string(),
            party_acronym: acronym.clone(),
            vote: kind,
            raw_vote: raw,
            member_count: *count,
        });
    }
    for absent in &vote.absences {
        if let Some(acronym) = text(absent) {
            let (kind, raw) = VoteKind::from_raw(ABSENT_LABEL);
            rows.party_votes.push(PartyVoteRow {
                roll_call_id: roll_call_id.to_string(),
                party_acronym: acronym,
                vote: kind,
                raw_vote: raw,
                member_count: None,
            });
        }
    }
}

/// Ballots of a full nominal list (`DetalheVotacao`, carrier of A3.1):
/// written exactly as stated — no completion, no substitution. A ballot
/// naming no cad id is dropped; there is no key to publish it under. The
/// name key is recorded per row (A4.1) and `NameKey::Full` is the default,
/// so a cad-id ballot (no name lookup happened) never misstates a match.
fn ballots_of(roll_call_id: &str, vote: &RawRollCall, rows: &mut InitiativeRows) {
    for ballot in &vote.ballots {
        let (Some(deputy_id), Some(stated)) = (opaque(&ballot.registration_id), text(&ballot.vote))
        else { continue };
        let (kind, raw) = VoteKind::from_raw(&stated);
        rows.ballots.push(VoteRecord {
            roll_call_id: roll_call_id.to_string(),
            deputy_id,
            vote: kind,
            raw_vote: raw,
            party_acronym: text(&ballot.acronym),
            vote_source: crate::domain::BallotSource::RollCall,
            provenance: None,
            name_key: crate::domain::NameKey::default(),
        });
    }
}
