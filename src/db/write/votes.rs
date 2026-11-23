//! Vote dataset writers: `votacao` (with the A3 outcome columns),
//! `votacao_partido` (party-level block, as published) and `voto` (one row =
//! one deputy ballot the AR actually stated, contract §5.8).
//! Owned by t5 (A2 split, A3 granularity).

use crate::db::DbError;
use crate::db::ingest::{InitiativeRows, PartyVoteRow, RollCallRow};
use crate::domain::VoteRecord;

/// `result` and `outcome_raw` both carry the verbatim AR result string: the
/// contract field may be normalized later, the verbatim must survive (A3).
const VOTACAO_SQL: &str = "INSERT INTO votacao (id, iniciativa_id, legislatura_id, vote_date,
                title, result, source_url, unanime, meeting, meeting_type, publication, outcome_raw)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
         ON CONFLICT (id) DO UPDATE SET iniciativa_id = $2, legislatura_id = $3, vote_date = $4,
             title = $5, result = $6, source_url = $7, unanime = $8, meeting = $9,
             meeting_type = $10, publication = $11, outcome_raw = $12";

const VOTACAO_PARTIDO_SQL: &str = "INSERT INTO votacao_partido (votacao_id, party_key, vote, raw_vote, member_count)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (votacao_id, party_key, vote) DO UPDATE SET raw_vote = $4, member_count = $5";

const VOTO_SQL: &str = "INSERT INTO voto (votacao_id, deputado_id, vote, raw_vote, party_acronym)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (votacao_id, deputado_id) DO UPDATE SET vote = $3, raw_vote = $4, party_acronym = $5";

/// Upsert a roll-call event with its published outcome columns (A3).
pub async fn upsert_votacao<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    row: &RollCallRow,
) -> Result<(), DbError> {
    let v = &row.vote;
    let o = &row.outcome;
    sqlx::query(VOTACAO_SQL)
        .bind(&v.id)
        .bind(&v.iniciativa_id)
        .bind(&v.legislatura_id)
        .bind(v.vote_date)
        .bind(v.title.as_deref())
        .bind(v.result.as_deref())
        .bind(v.source_url.as_deref())
        .bind(o.unanime)
        .bind(o.meeting.as_deref())
        .bind(o.meeting_type.as_deref())
        .bind(o.publication.as_deref())
        .bind(o.outcome_raw.as_deref())
        .execute(tx)
        .await?;
    Ok(())
}

/// Upsert one published party-level block (tech-lead A3).
pub async fn upsert_votacao_partido<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    p: &PartyVoteRow,
) -> Result<(), DbError> {
    sqlx::query(VOTACAO_PARTIDO_SQL)
        .bind(&p.votacao_id)
        .bind(&p.party_key)
        .bind(p.vote.as_str())
        .bind(p.raw_vote.as_deref())
        .bind(p.member_count)
        .execute(tx)
        .await?;
    Ok(())
}

/// Upsert one deputy ballot (§5.8). Never called with a ballot the AR did not
/// state — no expansion from party blocks, no completion (A3).
pub async fn upsert_voto<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    v: &VoteRecord,
) -> Result<(), DbError> {
    sqlx::query(VOTO_SQL)
        .bind(&v.votacao_id)
        .bind(&v.deputado_id)
        .bind(v.vote.as_str())
        .bind(v.raw_vote.as_deref())
        .bind(v.party_acronym.as_deref())
        .execute(tx)
        .await?;
    Ok(())
}

/// Write every vote row of one iniciativas replace in FK order: roll calls,
/// then their party blocks, then deputy ballots.
pub async fn write_vote_rows(
    conn: &mut sqlx::PgConnection,
    rows: &InitiativeRows,
) -> Result<(), DbError> {
    for v in &rows.votacoes {
        upsert_votacao(&mut *conn, v).await?;
    }
    for p in &rows.party_votes {
        upsert_votacao_partido(&mut *conn, p).await?;
    }
    for v in &rows.votos {
        upsert_voto(&mut *conn, v).await?;
    }
    Ok(())
}
