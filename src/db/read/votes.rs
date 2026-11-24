//! `db::read::votes` — deputy ballots for contract §5.5 (created by t3;
//! t4 appends `by_initiative` here per the item spec). A3: `ballots` rows
//! exist only where an AR payload stated a deputy-level ballot, so an
//! empty result for a known deputy is the conformant interim answer.
//! A4 §6 (t4b): §5.8 lists every stated ballot, recorded divergers
//! included; the §5.7 tally is computed over `vote_source = 'roll_call'`
//! ballots only, so a divergence-only roll call publishes no summary.

use chrono::NaiveDate;
use sqlx::PgPool;

use crate::db::DbError;

/// VoteRow is one §5.5 ballot. `vote` passes through the FR-6 vocabulary
/// exactly as stored: the t1 CHECK constrains it to the five contract
/// strings and to `raw_vote IS NOT NULL` iff `vote = 'other'`, so a
/// string→enum→string round-trip here would add a failure mode, not
/// safety. `initiative_title` is joined for display (§5.5).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct VoteRow {
    /// Ballot-cast initiative (opaque id, AD-6).
    pub initiative_id: String,
    /// Initiative title as published (Portuguese values, NFR-11).
    pub initiative_title: String,
    /// Normalized outcome, FR-6 vocabulary.
    pub vote: String,
    /// Original AR value; non-null only when `vote` is `other` (§4).
    pub raw_vote: Option<String>,
    /// Date of the roll call.
    pub vote_date: NaiveDate,
}

const VOTES_SQL: &str = "SELECT v.initiative_id, i.title AS initiative_title,
        vo.vote, vo.raw_vote, v.vote_date
 FROM ballots vo
 JOIN roll_calls v ON v.id = vo.roll_call_id
 JOIN initiatives i ON i.id = v.initiative_id
 WHERE vo.deputy_id = $1
 ORDER BY v.vote_date DESC, v.initiative_id ASC, v.id ASC
 LIMIT $2 OFFSET $3";

const VOTES_COUNT_SQL: &str = "SELECT count(*)::bigint FROM ballots vo WHERE vo.deputy_id = $1";

/// By_deputy returns one deputy's roll-call ballots across ALL its
/// mandates (§5.5 note), newest first with an `initiative_id` tie-break
/// (stable pagination, decision 2), plus the total for `meta.pagination`.
pub async fn by_deputy(
    pool: &PgPool,
    deputy_id: &str,
    limit: i64,
    offset: i64,
) -> Result<(Vec<VoteRow>, i64), DbError> {
    let total = sqlx::query_scalar::<_, i64>(VOTES_COUNT_SQL)
        .bind(deputy_id)
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query_as::<_, VoteRow>(VOTES_SQL)
        .bind(deputy_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    Ok((rows, total))
}

/// InitiativeVoteRow is one §5.8 ballot: the deputy identity is joined
/// for display; `party_acronym` is the affiliation AT VOTE TIME as the
/// record states it (nullable, §5.8 note). `vote_date` comes from
/// `roll_calls.vote_date` (`date NOT NULL` in the schema — a missing raw
/// date is an ingestion-side default, t5/t6), so the wire field is never
/// null and this read cannot 500 on it (t4 QA rule).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct InitiativeVoteRow {
    /// Voting deputy (opaque id, AD-6).
    pub deputy_id: String,
    /// Deputy name as published (Portuguese, NFR-11).
    pub deputy_name: String,
    /// Affiliation at vote time; `None` when the record omits it.
    pub party_acronym: Option<String>,
    /// Normalized outcome, FR-6 vocabulary.
    pub vote: String,
    /// Original AR value; non-null only when `vote` is `other` (§4).
    pub raw_vote: Option<String>,
    /// Date of the roll call.
    pub vote_date: NaiveDate,
}

/// VotesSummary is the §5.7 roll-call tally: ballot counts keyed by the
/// FR-6 vocabulary, computed exclusively from the `ballots` rows of complete
/// nominal roll calls (A3/NFR-3, A4 §6). Party tallies in
/// `party_block_votes` are never expanded into ballots and their
/// `member_count` is never summed in here, and the api layer never names
/// that table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VotesSummary {
    /// Count of `favorable` ballots.
    pub favorable: i64,
    /// Count of `against` ballots.
    pub against: i64,
    /// Count of `abstention` ballots.
    pub abstention: i64,
    /// Count of `absent` ballots.
    pub absent: i64,
    /// Count of `other` ballots.
    pub other: i64,
}

/// §5.8: every ballot across all `roll_calls` rows of one initiative,
/// recorded divergers included (A4 §6 keeps the officially published
/// individuals on the wire; only the §5.7 tally is roll-call-gated).
/// Contract order by deputy display name (`deputy_name` on the row, the
/// frozen wire key carried by the api DTO); `vote_date DESC, roll_call_id`
/// keep multi-vote initiatives deterministic across pages (decision 2).
const BY_INITIATIVE_SQL: &str = "SELECT d.id AS deputy_id, d.name AS deputy_name,
        vo.party_acronym, vo.vote, vo.raw_vote, v.vote_date
 FROM ballots vo
 JOIN roll_calls v ON v.id = vo.roll_call_id
 JOIN deputies d ON d.id = vo.deputy_id
 WHERE v.initiative_id = $1
 ORDER BY d.name ASC, v.vote_date DESC, v.id ASC
 LIMIT $2 OFFSET $3";

const BY_INITIATIVE_COUNT_SQL: &str = "SELECT count(*)::bigint
 FROM ballots vo JOIN roll_calls v ON v.id = vo.roll_call_id WHERE v.initiative_id = $1";

/// One ballot scan; one count per vocabulary key (the t1 CHECK
/// guarantees the five keys cover every stored `vote` value). A4 §6 /
/// decision 13: the `vote_source` predicate keeps the tally over the
/// ballots of a **complete** nominal roll call only. Recorded divergers
/// are real ballots (A4 §1) but three named dissenters summed together
/// read like a plenary result, so they are listed (§5.8) and never
/// summarised (§5.7). `vote_source` stays a filter, never a wire field
/// (FR-10, AD-3): the schema is backend-internal.
const SUMMARY_SQL: &str = "SELECT count(*) FILTER (WHERE vote = 'favorable')::bigint,
 count(*) FILTER (WHERE vote = 'against')::bigint,
 count(*) FILTER (WHERE vote = 'abstention')::bigint,
 count(*) FILTER (WHERE vote = 'absent')::bigint,
 count(*) FILTER (WHERE vote = 'other')::bigint, count(*)::bigint
 FROM ballots vo JOIN roll_calls v ON v.id = vo.roll_call_id
 WHERE v.initiative_id = $1 AND vo.vote_source = 'roll_call'";

/// By_initiative returns the §5.8 page plus the total for
/// `meta.pagination`; empty-but-200 is the conformant A3 interim answer
/// for an initiative whose records state no deputy-level ballots.
pub async fn by_initiative(
    pool: &PgPool,
    initiative_id: &str,
    limit: i64,
    offset: i64,
) -> Result<(Vec<InitiativeVoteRow>, i64), DbError> {
    let total = sqlx::query_scalar::<_, i64>(BY_INITIATIVE_COUNT_SQL)
        .bind(initiative_id)
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query_as::<_, InitiativeVoteRow>(BY_INITIATIVE_SQL)
        .bind(initiative_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    Ok((rows, total))
}

/// Votes_summary is the §5.7 tally, published only for a complete roll
/// call (A4 §6, decision 13): `None` — serialized `null`, never a zeroed
/// object the record does not state — when the initiative has no
/// `vote_source = 'roll_call'` ballots. That covers both refusals: a
/// `roll_call` carrying only party-level block votes (A3) and one carrying
/// only recorded divergers (A4 §6), while an initiative with both yields
/// the FR-6 grouping of its roll-call rows alone. A `null` here is a
/// completeness statement about the official record, not "no one voted":
/// the individuals stay visible through §5.8 and the outcome through
/// `estado`/`events`.
pub async fn votes_summary(pool: &PgPool, initiative_id: &str) -> Result<Option<VotesSummary>, DbError> {
    let (favorable, against, abstention, absent, other, roll_call_ballots) =
        sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64)>(SUMMARY_SQL)
            .bind(initiative_id)
            .fetch_one(pool)
            .await?;
    if roll_call_ballots == 0 {
        return Ok(None);
    }
    Ok(Some(VotesSummary { favorable, against, abstention, absent, other }))
}
