//! Initiative dataset writers: `iniciativa`, `author`, `iniciativa_event`
//! (contract §5.6/§5.7). t1's deterministic event-id rule lives here. Owned by
//! t5 (A2 split).

use crate::db::ingest::InitiativeRows;
use crate::db::raw_cache::content_sha256;
use crate::db::write::Tx;
use crate::db::write::votes::write_vote_rows;
use crate::db::DbError;
use crate::domain::norm::norm;
use crate::domain::{Author, Event, Initiative};

/// Deterministic `iniciativa_event` id: hex sha256 over the delimited key
/// `iniciativa_id|event_date|''|tipo|descricao` (schema comment, 0001). Pure.
pub fn initiative_event_id(iniciativa_id: &str, e: &Event) -> String {
    let date = e
        .date
        .map(|d| d.format("%Y-%m-%d").to_string())
        .unwrap_or_default();
    let key = format!(
        "{iniciativa_id}|{date}|{}|{}",
        e.kind,
        e.description.as_deref().unwrap_or("")
    );
    content_sha256(&key)
}

/// Upsert an iniciativa row; `title_norm`/`number_norm` via `domain::norm`.
pub async fn upsert_iniciativa<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    i: &Initiative,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO iniciativa (id, legislatura_id, title, title_norm, number, number_norm,
                                 tipo, estado, last_event_date, source_url)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (id) DO UPDATE SET legislatura_id = $2, title = $3, title_norm = $4,
                                        number = $5, number_norm = $6, tipo = $7, estado = $8,
                                        last_event_date = $9, source_url = $10",
    )
    .bind(&i.id)
    .bind(&i.legislatura_id)
    .bind(&i.title)
    .bind(norm(&i.title))
    .bind(i.number.as_deref())
    .bind(i.number.as_deref().map(|n| norm(n)))
    .bind(&i.tipo)
    .bind(i.estado.as_deref())
    .bind(i.last_event_date)
    .bind(i.source_url.as_deref())
    .execute(tx)
    .await?;
    Ok(())
}

/// Upsert one author at its published position within an iniciativa.
pub async fn upsert_author<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    iniciativa_id: &str,
    position: i32,
    a: &Author,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO author (iniciativa_id, position, name, party_acronym) VALUES ($1, $2, $3, $4)
         ON CONFLICT (iniciativa_id, position) DO UPDATE SET name = $3, party_acronym = $4",
    )
    .bind(iniciativa_id)
    .bind(position)
    .bind(&a.name)
    .bind(a.party_acronym.as_deref())
    .execute(tx)
    .await?;
    Ok(())
}

/// Upsert an event trail row under its deterministic [`initiative_event_id`].
pub async fn upsert_event<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    iniciativa_id: &str,
    e: &Event,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO iniciativa_event (id, iniciativa_id, event_date, tipo, descricao, ordinal)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (id) DO UPDATE SET iniciativa_id = $2, event_date = $3, tipo = $4,
                                        descricao = $5, ordinal = $6",
    )
    .bind(initiative_event_id(iniciativa_id, e))
    .bind(iniciativa_id)
    .bind(e.date)
    .bind(&e.kind)
    .bind(e.description.as_deref())
    .bind(e.ordinal)
    .execute(tx)
    .await?;
    Ok(())
}

/// Write one iniciativas replace inside the caller's transaction (FR-14):
/// parents first (FK order), then authors and trail events, then the vote
/// rows (`votes::write_vote_rows`, which also needs the `iniciativa` parent).
pub async fn write_iniciativas(tx: &mut Tx<'_>, rows: &InitiativeRows) -> Result<(), DbError> {
    for i in &rows.iniciativas {
        let conn = &mut **tx;
        upsert_iniciativa(conn, i).await?;
        write_children(&mut **tx, i).await?;
    }
    write_vote_rows(&mut **tx, rows).await
}

/// Authors then trail events, both in published order.
async fn write_children(
    conn: &mut sqlx::PgConnection,
    i: &Initiative,
) -> Result<(), DbError> {
    for (idx, a) in i.authors.iter().enumerate() {
        let position = i32::try_from(idx).unwrap_or(i32::MAX);
        upsert_author(&mut *conn, &i.id, position, a).await?;
    }
    for e in &i.events {
        upsert_event(&mut *conn, &i.id, e).await?;
    }
    Ok(())
}
