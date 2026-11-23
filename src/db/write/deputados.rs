//! Deputy dataset writers: `deputado` person rows and `mandato` rows
//! (contract §5.3, tech-lead decision 3). Owned by t5 (A2 split).

use crate::db::ingest::DeputiesRows;
use crate::db::write::Tx;
use crate::db::DbError;
use crate::domain::norm::norm;
use crate::domain::DeputadoMandate;

/// Upsert a deputy person row; `name_norm` is derived via `domain::norm`.
pub async fn upsert_deputado<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    id: &str,
    name: &str,
    source_url: Option<&str>,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO deputado (id, name, name_norm, source_url) VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET name = $2, name_norm = $3, source_url = $4",
    )
    .bind(id)
    .bind(name)
    .bind(norm(name))
    .bind(source_url)
    .execute(tx)
    .await?;
    Ok(())
}

/// Upsert a mandate row (person × legislature, party at mandate time).
pub async fn upsert_mandato<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    m: &DeputadoMandate,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO mandato (deputado_id, legislatura_id, partido_id, constituency) VALUES ($1, $2, $3, $4)
         ON CONFLICT (deputado_id, legislatura_id) DO UPDATE SET partido_id = $3, constituency = $4",
    )
    .bind(&m.deputado_id)
    .bind(&m.legislatura_id)
    .bind(m.party.as_ref().map(|p| p.id.clone()))
    .bind(m.constituency.as_deref())
    .execute(tx)
    .await?;
    Ok(())
}

/// Write one deputies replace inside the caller's transaction (FR-14):
/// persons first, then mandates (both reference the person row).
pub async fn write_deputies(tx: &mut Tx<'_>, rows: &DeputiesRows) -> Result<(), DbError> {
    for d in &rows.deputados {
        let conn = &mut **tx;
        upsert_deputado(conn, &d.person.id, &d.person.name, d.source_url.as_deref()).await?;
    }
    for m in &rows.mandates {
        let conn = &mut **tx;
        upsert_mandato(conn, m).await?;
    }
    Ok(())
}
