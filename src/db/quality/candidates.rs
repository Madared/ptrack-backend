//! The crosscheck's candidate reads (FR-28): which roll call each legislature
//! is checked on, and the two granularities the comparer consumes — the
//! `party_block_votes` group blocks and the `ballots` deputy rows, both
//! carrying the A4 §8 audit keys. Read-only; our side of one comparison only.

use chrono::NaiveDate;
use serde::Serialize;
use sqlx::PgPool;

use crate::db::DbError;

/// One deterministic crosscheck candidate: a roll call of one legislature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct Candidate {
    /// Roll call to compare (`roll_calls.id`).
    pub roll_call_id: String,
    /// Initiative the vote belongs to (the source's join key).
    pub initiative_id: String,
    /// Date of the vote, for the report line.
    pub vote_date: NaiveDate,
    /// Published outcome value (Portuguese, NFR-11).
    pub result: Option<String>,
    /// The AR's own URL for this vote (auditable, FR-8).
    pub ar_source_url: Option<String>,
    /// Group blocks the record published for it.
    pub blocks: i64,
    /// Distinct FR-6 values present among those blocks.
    pub buckets: i64,
    /// Deputy-level rows the record states for it (A4 divergers).
    pub ballots: i64,
}

/// Candidates for one legislature, deterministically ordered so every re-run
/// checks the same vote (FR-28 AC).
///
/// Preference, tie-broken by `vote_date ASC, roll_call_id ASC`: rows the AR
/// printed as a division (`result` stated, so the outcome is unambiguous),
/// then more deputy-level rows (an identity comparison is stronger than a
/// count comparison), then more outcome buckets, then more group blocks. A
/// roll call with neither blocks nor ballots cannot be compared at all and is
/// left out — the caller reports `no_data` when the list comes back empty.
pub async fn candidates(pool: &PgPool, legislature_id: &str) -> Result<Vec<Candidate>, DbError> {
    const CANDIDATES_SQL: &str = "SELECT r.id AS roll_call_id, r.initiative_id, r.vote_date,
        r.result, r.source_url AS ar_source_url,
        (SELECT count(*) FROM party_block_votes p
          WHERE p.roll_call_id = r.id)::bigint AS blocks,
        (SELECT count(DISTINCT p.vote) FROM party_block_votes p
          WHERE p.roll_call_id = r.id)::bigint AS buckets,
        (SELECT count(*) FROM ballots b WHERE b.roll_call_id = r.id)::bigint AS ballots
 FROM roll_calls r
 WHERE r.legislature_id = $1 AND r.result IS NOT NULL AND r.result <> ''
   AND EXISTS (SELECT 1 FROM party_block_votes p WHERE p.roll_call_id = r.id)
 ORDER BY ballots DESC, buckets DESC, blocks DESC, r.vote_date ASC, r.id ASC
 LIMIT 20";
    let rows = sqlx::query_as::<_, Candidate>(CANDIDATES_SQL)
        .bind(legislature_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

/// Group blocks the AR published for one roll call (`party_block_votes`).
///
/// Read only to build OUR side of the report: A4 forbids presenting a
/// group-level roll call as a discrepancy, so the comparer treats these as a
/// group comparison and never derives ballots from them.
pub async fn group_blocks(pool: &PgPool, roll_call_id: &str) -> Result<Vec<GroupBlock>, DbError> {
    const BLOCKS_SQL: &str = "SELECT party_acronym, vote, raw_vote, member_count
 FROM party_block_votes WHERE roll_call_id = $1
 ORDER BY party_acronym ASC, vote ASC";
    let rows = sqlx::query_as::<_, GroupBlock>(BLOCKS_SQL)
        .bind(roll_call_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

/// Group block as the record states it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct GroupBlock {
    /// Group acronym as published.
    pub party_acronym: String,
    /// FR-6 normalized value of the printed block label.
    pub vote: String,
    /// Verbatim label, non-null only when `vote` is `other` (contract §4).
    pub raw_vote: Option<String>,
    /// Count the AR printed next to the acronym, when it printed one.
    pub member_count: Option<i32>,
}

/// Deputy-level rows stated for one roll call, carrying the identity keys the
/// A4 §8 report must print: `ballot_kind` (internal `vote_source`) and
/// `name_key` (the A4.1 resolution key), plus the parliamentary name that
/// roster published (A6: `deputy_parliamentary_names` is per legislature, so
/// the checked era — not the newest one — supplies the name).
pub async fn ballots(pool: &PgPool, roll_call_id: &str) -> Result<Vec<BallotRow>, DbError> {
    const BALLOTS_SQL: &str = "SELECT b.deputy_id, d.name, n.short_name, b.party_acronym,
        b.vote, b.raw_vote, b.vote_source AS ballot_kind, b.name_key
 FROM ballots b
 JOIN deputies d ON d.id = b.deputy_id
 JOIN roll_calls r ON r.id = b.roll_call_id
 LEFT JOIN deputy_parliamentary_names n
        ON n.deputy_id = b.deputy_id AND n.legislature_id = r.legislature_id
 WHERE b.roll_call_id = $1
 ORDER BY d.name ASC, b.deputy_id ASC";
    let rows = sqlx::query_as::<_, BallotRow>(BALLOTS_SQL)
        .bind(roll_call_id)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

/// Deputy-level row as the record states it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct BallotRow {
    /// Deputy the row is keyed to.
    pub deputy_id: String,
    /// Official full name.
    pub name: String,
    /// Parliamentary name published for THIS legislature, when it states one.
    pub short_name: Option<String>,
    /// Group affiliation at vote time.
    pub party_acronym: Option<String>,
    /// FR-6 normalized value.
    pub vote: String,
    /// Verbatim printed state, non-null only when `vote` is `other`.
    pub raw_vote: Option<String>,
    /// `roll_call` or `recorded_divergence` (A4; internal column).
    pub ballot_kind: String,
    /// `full_name` or `parliamentary_name` (A4.1; internal column).
    pub name_key: String,
}
