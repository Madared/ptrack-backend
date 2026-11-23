//! `db::read::reference` — reference-list reads for contract §5.1/§5.2
//! (owned by t3). SQL lives only in `db/` (`.pi/STYLE.md`); the ordering
//! here is the contract's, so it belongs to the query, not the handler.

use chrono::NaiveDate;
use sqlx::PgPool;

use crate::db::DbError;
use crate::domain::{Legislatura, Partido};

/// Legislaturas returns ALL ingested legislatures (current plus backfilled,
/// §5 Rev-2 note) ordered `number DESC` (§5.1); no pagination by contract.
pub async fn legislaturas(pool: &PgPool) -> Result<Vec<Legislatura>, DbError> {
    let rows = sqlx::query_as::<_, LegislaturaRow>(
        "SELECT id, number, start_date, end_date FROM legislatura ORDER BY number DESC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Legislatura::from).collect())
}

/// Partidos returns the maintained party reference list ordered
/// `acronym ASC` (§5.2); no pagination by contract.
pub async fn partidos(pool: &PgPool) -> Result<Vec<Partido>, DbError> {
    let rows = sqlx::query_as::<_, PartidoRow>(
        "SELECT id, acronym, name FROM partido ORDER BY acronym ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Partido::from).collect())
}

#[derive(sqlx::FromRow)]
struct LegislaturaRow {
    id: String,
    number: i32,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
struct PartidoRow {
    id: String,
    acronym: String,
    name: String,
}

impl From<LegislaturaRow> for Legislatura {
    fn from(r: LegislaturaRow) -> Self {
        Self { id: r.id, number: r.number, start_date: r.start_date, end_date: r.end_date }
    }
}

impl From<PartidoRow> for Partido {
    fn from(r: PartidoRow) -> Self {
        Self { id: r.id, acronym: r.acronym, name: r.name }
    }
}
