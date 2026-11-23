//! Idempotent dataset upserts (FR-14): every write is `INSERT ... ON CONFLICT`
//! so re-running the same payload changes zero rows. Owned by t1; t5 calls
//! these inside a single transaction per dataset replace (see [`begin`]).

use sqlx::PgTransaction;

use crate::db::DbError;
use crate::domain::norm::norm;
use crate::domain::{
    Author, DeputadoMandate, Event, Initiative, Legislatura, Partido, RollCallVote, VoteRecord,
};

/// A live transaction; t5 opens one with [`begin`] per dataset replace.
pub type Tx<'c> = PgTransaction<'c>;

/// Begin a transaction on the pool (all-or-nothing dataset replaces, FR-14).
pub async fn begin(pool: &sqlx::PgPool) -> Result<Tx<'static>, DbError> {
    Ok(pool.begin().await?)
}

/// Deterministic `iniciativa_event` id: hex sha256 over the delimited key
/// `iniciativa_id|event_date|''|tipo|descricao` (schema comment, 0001). Pure.
pub fn initiative_event_id(iniciativa_id: &str, e: &Event) -> String {
    let date = e.date.map(|d| d.format("%Y-%m-%d").to_string()).unwrap_or_default();
    let key = format!("{iniciativa_id}|{date}|{}|{}", e.kind, e.description.as_deref().unwrap_or(""));
    crate::db::raw_cache::content_sha256(&key)
}

/// Upsert a legislature.
pub async fn upsert_legislatura<'e>(tx: impl sqlx::PgExecutor<'e>, l: &Legislatura) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO legislatura (id, number, start_date, end_date) VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET number = $2, start_date = $3, end_date = $4",
    )
    .bind(&l.id).bind(l.number).bind(l.start_date).bind(l.end_date)
    .execute(tx).await?;
    Ok(())
}

/// Upsert a party (id = lowercase acronym).
pub async fn upsert_partido<'e>(tx: impl sqlx::PgExecutor<'e>, p: &Partido) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO partido (id, acronym, name) VALUES ($1, $2, $3)
         ON CONFLICT (id) DO UPDATE SET acronym = $2, name = $3",
    )
    .bind(&p.id).bind(&p.acronym).bind(&p.name)
    .execute(tx).await?;
    Ok(())
}

/// Upsert a deputy person row; `name_norm` is derived via `domain::norm`.
pub async fn upsert_deputado<'e>(tx: impl sqlx::PgExecutor<'e>, id: &str, name: &str, source_url: Option<&str>) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO deputado (id, name, name_norm, source_url) VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET name = $2, name_norm = $3, source_url = $4",
    )
    .bind(id).bind(name).bind(norm(name)).bind(source_url)
    .execute(tx).await?;
    Ok(())
}

/// Upsert a mandate row (person x legislature, party at mandate time).
pub async fn upsert_mandato<'e>(tx: impl sqlx::PgExecutor<'e>, m: &DeputadoMandate) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO mandato (deputado_id, legislatura_id, partido_id, constituency) VALUES ($1, $2, $3, $4)
         ON CONFLICT (deputado_id, legislatura_id) DO UPDATE SET partido_id = $3, constituency = $4",
    )
    .bind(&m.deputado_id).bind(&m.legislatura_id)
    .bind(m.party.as_ref().map(|p| p.id.clone())).bind(m.constituency.as_deref())
    .execute(tx).await?;
    Ok(())
}

/// Upsert an iniciativa row; `title_norm`/`number_norm` via `domain::norm`.
pub async fn upsert_iniciativa<'e>(tx: impl sqlx::PgExecutor<'e>, i: &Initiative) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO iniciativa (id, legislatura_id, title, title_norm, number, number_norm,
                                 tipo, estado, last_event_date, source_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (id) DO UPDATE SET legislatura_id = $2, title = $3, title_norm = $4,
                                        number = $5, number_norm = $6, tipo = $7, estado = $8,
                                        last_event_date = $9, source_url = $10",
    )
    .bind(&i.id).bind(&i.legislatura_id).bind(&i.title).bind(norm(&i.title))
    .bind(i.number.as_deref()).bind(i.number.as_deref().map(|n| norm(n)))
    .bind(&i.tipo).bind(i.estado.as_deref()).bind(i.last_event_date).bind(i.source_url.as_deref())
    .execute(tx).await?;
    Ok(())
}

/// Upsert one author at its published position within an iniciativa.
pub async fn upsert_author<'e>(tx: impl sqlx::PgExecutor<'e>, iniciativa_id: &str, position: i32, a: &Author) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO author (iniciativa_id, position, name, party_acronym) VALUES ($1, $2, $3, $4)
         ON CONFLICT (iniciativa_id, position) DO UPDATE SET name = $3, party_acronym = $4",
    )
    .bind(iniciativa_id).bind(position).bind(&a.name).bind(a.party_acronym.as_deref())
    .execute(tx).await?;
    Ok(())
}

/// Upsert an event trail row under its deterministic [`initiative_event_id`].
pub async fn upsert_event<'e>(tx: impl sqlx::PgExecutor<'e>, iniciativa_id: &str, e: &Event) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO iniciativa_event (id, iniciativa_id, event_date, tipo, descricao, ordinal)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (id) DO UPDATE SET iniciativa_id = $2, event_date = $3, tipo = $4,
                                        descricao = $5, ordinal = $6",
    )
    .bind(initiative_event_id(iniciativa_id, e)).bind(iniciativa_id)
    .bind(e.date).bind(&e.kind).bind(e.description.as_deref()).bind(e.ordinal)
    .execute(tx).await?;
    Ok(())
}

/// Upsert a roll-call event.
pub async fn upsert_votacao<'e>(tx: impl sqlx::PgExecutor<'e>, v: &RollCallVote) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO votacao (id, iniciativa_id, legislatura_id, vote_date, title, result, source_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (id) DO UPDATE SET iniciativa_id = $2, legislatura_id = $3, vote_date = $4,
                                        title = $5, result = $6, source_url = $7",
    )
    .bind(&v.id).bind(&v.iniciativa_id).bind(&v.legislatura_id).bind(v.vote_date)
    .bind(v.title.as_deref()).bind(v.result.as_deref()).bind(v.source_url.as_deref())
    .execute(tx).await?;
    Ok(())
}

/// Upsert one ballot (§5.8): re-inserting the identical vote changes nothing.
pub async fn upsert_voto<'e>(tx: impl sqlx::PgExecutor<'e>, v: &VoteRecord) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO voto (votacao_id, deputado_id, vote, raw_vote, party_acronym)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (votacao_id, deputado_id) DO UPDATE SET vote = $3, raw_vote = $4, party_acronym = $5",
    )
    .bind(&v.votacao_id).bind(&v.deputado_id).bind(v.vote.as_str())
    .bind(v.raw_vote.as_deref()).bind(v.party_acronym.as_deref())
    .execute(tx).await?;
    Ok(())
}
