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
