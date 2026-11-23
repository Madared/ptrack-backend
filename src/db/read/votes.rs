//! `db::read::votes` — deputy ballots for contract §5.5 (created by t3;
//! t4 appends `by_iniciativa` here per the item spec). A3: `voto` rows
//! exist only where an AR payload stated a deputy-level ballot, so an
//! empty result for a known deputy is the conformant interim answer.

use chrono::NaiveDate;
use sqlx::PgPool;

use crate::db::DbError;

/// VoteRow is one §5.5 ballot. `vote` passes through the FR-6 vocabulary
/// exactly as stored: the t1 CHECK constrains it to the five contract
/// strings and to `raw_vote IS NOT NULL` iff `vote = 'other'`, so a
/// string→enum→string round-trip here would add a failure mode, not
/// safety. `iniciativa_title` is joined for display (§5.5).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct VoteRow {
    /// Ballot-cast initiative (opaque id, AD-6).
    pub iniciativa_id: String,
    /// Initiative title as published (Portuguese values, NFR-11).
    pub iniciativa_title: String,
    /// Normalized outcome, FR-6 vocabulary.
    pub vote: String,
    /// Original AR value; non-null only when `vote` is `other` (§4).
    pub raw_vote: Option<String>,
    /// Date of the roll call.
    pub vote_date: NaiveDate,
}

const VOTES_SQL: &str = "SELECT v.iniciativa_id, i.title AS iniciativa_title,
        vo.vote, vo.raw_vote, v.vote_date
 FROM voto vo
 JOIN votacao v ON v.id = vo.votacao_id
 JOIN iniciativa i ON i.id = v.iniciativa_id
 WHERE vo.deputado_id = $1
 ORDER BY v.vote_date DESC, v.iniciativa_id ASC, v.id ASC
 LIMIT $2 OFFSET $3";

const VOTES_COUNT_SQL: &str = "SELECT count(*)::bigint FROM voto vo WHERE vo.deputado_id = $1";

/// By_deputado returns one deputy's roll-call ballots across ALL its
/// mandates (§5.5 note), newest first with an `iniciativa_id` tie-break
/// (stable pagination, decision 2), plus the total for `meta.pagination`.
pub async fn by_deputado(
    pool: &PgPool,
    deputado_id: &str,
    limit: i64,
    offset: i64,
) -> Result<(Vec<VoteRow>, i64), DbError> {
    let total = sqlx::query_scalar::<_, i64>(VOTES_COUNT_SQL)
        .bind(deputado_id)
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query_as::<_, VoteRow>(VOTES_SQL)
        .bind(deputado_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    Ok((rows, total))
}

/// IniciativaVoteRow is one §5.8 ballot: the deputy identity is joined
/// for display; `party_acronym` is the affiliation AT VOTE TIME as the
/// record states it (nullable, §5.8 note). `vote_date` comes from
/// `votacao.vote_date` (`date NOT NULL` in the schema — a missing raw
/// date is an ingestion-side default, t5/t6), so the wire field is never
/// null and this read cannot 500 on it (t4 QA rule).
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct IniciativaVoteRow {
    /// Voting deputy (opaque id, AD-6).
    pub deputado_id: String,
    /// Deputy name as published (Portuguese, NFR-11).
    pub deputado_name: String,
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
/// FR-6 vocabulary, computed exclusively from `voto` rows (A3/NFR-3:
/// party tallies in `votacao_partido` are never expanded into ballots,
/// and the api layer never names that table).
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

/// §5.8: every ballot across all `votacao` rows of one iniciativa.
/// Contract order `deputado_name ASC`; `vote_date DESC, votacao_id` keep
/// multi-vote iniciativas deterministic across pages (decision 2).
const BY_INICIATIVA_SQL: &str = "SELECT d.id AS deputado_id, d.name AS deputado_name,
        vo.party_acronym, vo.vote, vo.raw_vote, v.vote_date
 FROM voto vo
 JOIN votacao v ON v.id = vo.votacao_id
 JOIN deputado d ON d.id = vo.deputado_id
 WHERE v.iniciativa_id = $1
 ORDER BY d.name ASC, v.vote_date DESC, v.id ASC
 LIMIT $2 OFFSET $3";

const BY_INICIATIVA_COUNT_SQL: &str = "SELECT count(*)::bigint
 FROM voto vo JOIN votacao v ON v.id = vo.votacao_id WHERE v.iniciativa_id = $1";

/// One ballot scan; one count per vocabulary key (the t1 CHECK
/// guarantees the five keys cover every stored `vote` value).
const SUMMARY_SQL: &str = "SELECT count(*) FILTER (WHERE vote = 'favorable')::bigint,
 count(*) FILTER (WHERE vote = 'against')::bigint,
 count(*) FILTER (WHERE vote = 'abstention')::bigint,
 count(*) FILTER (WHERE vote = 'absent')::bigint,
 count(*) FILTER (WHERE vote = 'other')::bigint, count(*)::bigint
 FROM voto vo JOIN votacao v ON v.id = vo.votacao_id WHERE v.iniciativa_id = $1";

/// By_iniciativa returns the §5.8 page plus the total for
/// `meta.pagination`; empty-but-200 is the conformant A3 interim answer
/// for an iniciativa whose records state no deputy-level ballots.
pub async fn by_iniciativa(
    pool: &PgPool,
    iniciativa_id: &str,
    limit: i64,
    offset: i64,
) -> Result<(Vec<IniciativaVoteRow>, i64), DbError> {
    let total = sqlx::query_scalar::<_, i64>(BY_INICIATIVA_COUNT_SQL)
        .bind(iniciativa_id)
        .fetch_one(pool)
        .await?;
    let rows = sqlx::query_as::<_, IniciativaVoteRow>(BY_INICIATIVA_SQL)
        .bind(iniciativa_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    Ok((rows, total))
}

/// Votes_summary is the §5.7 tally: `None` when the iniciativa has no
/// roll-call ballots — the contract marks the field optional and t4
/// serializes `null`, never a zeroed object the record does not state
/// (A3: a `votacao` carrying only party-level data yields no tally).
pub async fn votes_summary(pool: &PgPool, iniciativa_id: &str) -> Result<Option<VotesSummary>, DbError> {
    let (favorable, against, abstention, absent, other, ballots) =
        sqlx::query_as::<_, (i64, i64, i64, i64, i64, i64)>(SUMMARY_SQL)
            .bind(iniciativa_id)
            .fetch_one(pool)
            .await?;
    if ballots == 0 {
        return Ok(None);
    }
    Ok(Some(VotesSummary { favorable, against, abstention, absent, other }))
}
