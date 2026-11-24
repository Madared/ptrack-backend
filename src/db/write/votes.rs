//! Vote dataset writers: `roll_calls` (with the A3 outcome columns),
//! `party_block_votes` (party-level block, as published — A3/A4, the
//! English SQL name mandated by `.pi/STYLE.md` rev 5) and `ballots` (one row =
//! one deputy ballot the AR actually stated, contract §5.8).
//! Owned by t5 (A2 split, A3 granularity, A4 divergers).

use crate::db::DbError;
use crate::db::ingest::{InitiativeRows, PartyVoteRow, RollCallRow};
use crate::domain::VoteRecord;

/// `result` and `outcome_raw` both carry the verbatim AR result string: the
/// contract field may be normalized later, the verbatim must survive (A3).
const ROLL_CALL_SQL: &str = "INSERT INTO roll_calls (id, initiative_id, legislature_id, vote_date,
                title, result, source_url, unanimous, meeting, meeting_type, publication, outcome_raw)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT (id) DO UPDATE SET initiative_id = $2, legislature_id = $3, vote_date = $4,
             title = $5, result = $6, source_url = $7, unanimous = $8, meeting = $9,
             meeting_type = $10, publication = $11, outcome_raw = $12";

const PARTY_BLOCK_SQL: &str = "INSERT INTO party_block_votes (roll_call_id, party_acronym, vote,
                raw_vote, member_count)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (roll_call_id, party_acronym, vote)
         DO UPDATE SET raw_vote = $4, member_count = $5";

/// Ballots carry their carrier (`vote_source`, A4), the name key that
/// resolved them (`name_key`, A4.1) and, for a recorded divergence, the
/// verbatim printed fragment (`provenance`). The
/// `(vote='other') = (raw_vote IS NOT NULL)` CHECK is untouched.
const BALLOT_SQL: &str = "INSERT INTO ballots (roll_call_id, deputy_id, vote, raw_vote, party_acronym,
                vote_source, provenance, name_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
         ON CONFLICT (roll_call_id, deputy_id) DO UPDATE SET vote = $3, raw_vote = $4,
             party_acronym = $5, vote_source = $6, provenance = $7, name_key = $8";

/// Upsert a roll-call event with its published outcome columns (A3).
pub async fn upsert_roll_call<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    row: &RollCallRow,
) -> Result<(), DbError> {
    let v = &row.vote;
    let o = &row.outcome;
    sqlx::query(ROLL_CALL_SQL)
        .bind(&v.id)
        .bind(&v.initiative_id)
        .bind(&v.legislature_id)
        .bind(v.vote_date)
        .bind(v.title.as_deref())
        .bind(v.result.as_deref())
        .bind(v.source_url.as_deref())
        .bind(o.unanimous)
        .bind(o.meeting.as_deref())
        .bind(o.meeting_type.as_deref())
        .bind(o.publication.as_deref())
        .bind(o.outcome_raw.as_deref())
        .execute(tx)
        .await?;
    Ok(())
}

/// Upsert one published party-level block (tech-lead A3; `member_count`
/// only where the AR states one — A4 §2).
pub async fn upsert_party_block_vote<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    p: &PartyVoteRow,
) -> Result<(), DbError> {
    sqlx::query(PARTY_BLOCK_SQL)
        .bind(&p.roll_call_id)
        .bind(&p.party_acronym)
        .bind(p.vote.as_str())
        .bind(p.raw_vote.as_deref())
        .bind(p.member_count)
        .execute(tx)
        .await?;
    Ok(())
}

/// Upsert one deputy ballot (§5.8). Never called with a ballot the AR did
/// not state — no expansion from party blocks, no completion (A3/A4).
pub async fn upsert_ballot<'e>(tx: impl sqlx::PgExecutor<'e>, v: &VoteRecord) -> Result<(), DbError> {
    sqlx::query(BALLOT_SQL)
        .bind(&v.roll_call_id)
        .bind(&v.deputy_id)
        .bind(v.vote.as_str())
        .bind(v.raw_vote.as_deref())
        .bind(v.party_acronym.as_deref())
        .bind(v.vote_source.as_str())
        .bind(v.provenance.as_deref())
        .bind(v.name_key.as_str())
        .execute(tx)
        .await?;
    Ok(())
}

/// Write every vote row of one iniciativas replace in FK order: roll calls,
/// then their party blocks, then deputy ballots (A4 §4).
pub async fn write_vote_rows(
    conn: &mut sqlx::PgConnection,
    rows: &InitiativeRows,
) -> Result<(), DbError> {
    for v in &rows.roll_calls {
        upsert_roll_call(&mut *conn, v).await?;
    }
    for p in &rows.party_votes {
        upsert_party_block_vote(&mut *conn, p).await?;
    }
    for v in &rows.ballots {
        upsert_ballot(&mut *conn, v).await?;
    }
    Ok(())
}
