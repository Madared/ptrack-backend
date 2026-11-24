//! `db::read::reference` — reference-list reads for contract §5.1/§5.2
//! (owned by t3). SQL lives only in `db/` (`.pi/STYLE.md`); the ordering
//! here is the contract's, so it belongs to the query, not the handler.

use chrono::NaiveDate;
use sqlx::PgPool;

use crate::db::DbError;
use crate::domain::{Legislature, Party};

/// Legislatures returns ALL ingested legislatures (current plus backfilled,
/// §5 Rev-2 note) ordered `number DESC` (§5.1); no pagination by contract.
pub async fn legislatures(pool: &PgPool) -> Result<Vec<Legislature>, DbError> {
    let rows = sqlx::query_as::<_, LegislatureRow>(
        "SELECT id, number, start_date, end_date FROM legislatures ORDER BY number DESC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Legislature::from).collect())
}

/// Partidos returns the maintained party reference list ordered
/// `acronym ASC` (§5.2); no pagination by contract.
pub async fn parties(pool: &PgPool) -> Result<Vec<Party>, DbError> {
    let rows = sqlx::query_as::<_, PartyRow>(
        "SELECT id, acronym, name FROM parties ORDER BY acronym ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Party::from).collect())
}

#[derive(sqlx::FromRow)]
struct LegislatureRow {
    id: String,
    number: i32,
    start_date: NaiveDate,
    end_date: Option<NaiveDate>,
}

#[derive(sqlx::FromRow)]
struct PartyRow {
    id: String,
    acronym: String,
    name: String,
}

impl From<LegislatureRow> for Legislature {
    fn from(r: LegislatureRow) -> Self {
        Self { id: r.id, number: r.number, start_date: r.start_date, end_date: r.end_date }
    }
}

impl From<PartyRow> for Party {
    fn from(r: PartyRow) -> Self {
        Self { id: r.id, acronym: r.acronym, name: r.name }
    }
}
