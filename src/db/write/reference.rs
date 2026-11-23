//! Reference dataset writers: `legislatura` + `partido` (contract §5.1/§5.2).
//! Every statement is an upsert, so re-running a payload changes zero rows
//! (FR-14). Owned by t5 (A2 split of `db::write`).

use crate::db::ingest::ReferenceRows;
use crate::db::write::Tx;
use crate::db::DbError;
use crate::domain::{Legislatura, Partido};

/// Upsert a legislature.
pub async fn upsert_legislatura<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    l: &Legislatura,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO legislatura (id, number, start_date, end_date) VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET number = $2, start_date = $3, end_date = $4",
    )
    .bind(&l.id)
    .bind(l.number)
    .bind(l.start_date)
    .bind(l.end_date)
    .execute(tx)
    .await?;
    Ok(())
}

/// Upsert a party (id = lowercase acronym, schema rule).
pub async fn upsert_partido<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    p: &Partido,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO partido (id, acronym, name) VALUES ($1, $2, $3)
         ON CONFLICT (id) DO UPDATE SET acronym = $2, name = $3",
    )
    .bind(&p.id)
    .bind(&p.acronym)
    .bind(&p.name)
    .execute(tx)
    .await?;
    Ok(())
}

/// Write one reference replace inside the caller's transaction (FR-14).
pub async fn write_reference(tx: &mut Tx<'_>, rows: &ReferenceRows) -> Result<(), DbError> {
    for l in &rows.legislaturas {
        upsert_legislatura(&mut **tx, l).await?;
    }
    for p in &rows.partidos {
        upsert_partido(&mut **tx, p).await?;
    }
    Ok(())
}

/// Insert-only legislature replace: the FK closure of a dataset run that did
/// not include the `legislaturas` dataset. Existing rows keep the values the
/// reference dataset authored (`DO NOTHING`), so freshness stays honest.
pub async fn write_legislatura_closure(tx: &mut Tx<'_>, rows: &[Legislatura]) -> Result<(), DbError> {
    for l in rows {
        sqlx::query(
            "INSERT INTO legislatura (id, number, start_date, end_date) VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&l.id)
        .bind(l.number)
        .bind(l.start_date)
        .bind(l.end_date)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Insert-only party rows for the FK closure of the `deputados` replace.
pub async fn write_partido_closure(tx: &mut Tx<'_>, rows: &[Partido]) -> Result<(), DbError> {
    for p in rows {
        sqlx::query(
            "INSERT INTO partido (id, acronym, name) VALUES ($1, $2, $3)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind(&p.id)
        .bind(&p.acronym)
        .bind(&p.name)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Reference closure of any dataset run: parties then legislatures (mandates
/// reference both; `mandato.partido_id` is nullable so order is free).
pub async fn write_closure(tx: &mut Tx<'_>, rows: &ReferenceRows) -> Result<(), DbError> {
    write_legislatura_closure(tx, &rows.legislaturas).await?;
    write_partido_closure(tx, &rows.partidos).await
}
