//! Idempotent dataset upserts (FR-14): every statement is `INSERT ... ON
//! CONFLICT ... DO UPDATE`, so re-running an identical payload changes zero
//! rows. t1 declared these entry points in one file; t5 (tech-lead A2 ruling)
//! split the module into this directory — `db::write::…` call sites are
//! unchanged.
//!
//! Row writers take `impl sqlx::PgExecutor<'e>` (runs on the pool or inside a
//! transaction); dataset writers take `&mut Tx<'_>` so one dataset replace
//! stays one transaction (FR-14 all-or-nothing).

pub mod deputies;
pub mod initiatives;
pub mod reference;
pub mod votes;

use sqlx::{PgPool, PgTransaction, Row};

use crate::db::DbError;

pub use deputies::{upsert_deputy, upsert_mandate};
pub use initiatives::{initiative_event_id, upsert_author, upsert_event, upsert_initiative};
pub use reference::{upsert_legislature, upsert_party};
pub use votes::{upsert_party_block_vote, upsert_roll_call, upsert_ballot};

/// A live transaction; ingestion opens one with [`begin`] per dataset replace.
pub type Tx<'c> = PgTransaction<'c>;

/// Begin a transaction on the pool (all-or-nothing dataset replaces, FR-14).
pub async fn begin(pool: &PgPool) -> Result<Tx<'static>, DbError> {
    Ok(pool.begin().await?)
}

/// Live rows a dataset already serves, the input to the FR-14 zero-row wipe
/// guard (`legislature_id` is ignored by the two reference tables).
pub async fn dataset_row_count<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    dataset: &str,
    legislature_id: &str,
) -> Result<i64, DbError> {
    const LEGISLATURES_SQL: &str = "SELECT count(*)::bigint AS n FROM legislatures";
    const PARTIES_SQL: &str = "SELECT count(*)::bigint AS n FROM parties";
    const DEPUTIES_SQL: &str = "SELECT count(*)::bigint AS n FROM mandates WHERE legislature_id = $1";
    const INITIATIVES_SQL: &str = "SELECT count(*)::bigint AS n FROM initiatives WHERE legislature_id = $1";
    let (sql, scoped) = match dataset {
        "legislaturas" => (LEGISLATURES_SQL, false),
        "partidos" => (PARTIES_SQL, false),
        "deputados" => (DEPUTIES_SQL, true),
        "iniciativas" => (INITIATIVES_SQL, true),
        // Unknown dataset name: a caller bug, surfaced as its own error class
        // (never a fabricated row-not-found, which the api would map to a
        // driver failure, and never a silent count of some other table).
        _ => return Err(DbError::UnknownDataset(dataset.to_string())),
    };
    let mut q = sqlx::query(sql);
    if scoped {
        q = q.bind(legislature_id);
    }
    let row = q.fetch_one(tx).await?;
    Ok(row.get::<i64, _>("n"))
}
