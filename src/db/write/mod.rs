//! Idempotent dataset upserts (FR-14): every statement is `INSERT ... ON
//! CONFLICT ... DO UPDATE`, so re-running an identical payload changes zero
//! rows. t1 declared these entry points in one file; t5 (tech-lead A2 ruling)
//! split the module into this directory — `db::write::…` call sites are
//! unchanged.
//!
//! Row writers take `impl sqlx::PgExecutor<'e>` (runs on the pool or inside a
//! transaction); dataset writers take `&mut Tx<'_>` so one dataset replace
//! stays one transaction (FR-14 all-or-nothing).

pub mod deputados;
pub mod iniciativas;
pub mod reference;
pub mod votes;

use sqlx::{PgPool, PgTransaction, Row};

use crate::db::DbError;

pub use deputados::{upsert_deputado, upsert_mandato};
pub use iniciativas::{initiative_event_id, upsert_author, upsert_event, upsert_iniciativa};
pub use reference::{upsert_legislatura, upsert_partido};
pub use votes::{upsert_votacao, upsert_votacao_partido, upsert_voto};

/// A live transaction; ingestion opens one with [`begin`] per dataset replace.
pub type Tx<'c> = PgTransaction<'c>;

/// Begin a transaction on the pool (all-or-nothing dataset replaces, FR-14).
pub async fn begin(pool: &PgPool) -> Result<Tx<'static>, DbError> {
    Ok(pool.begin().await?)
}

/// Live rows a dataset already serves, the input to the FR-14 zero-row wipe
/// guard (`legislatura_id` is ignored by the two reference tables).
pub async fn dataset_row_count<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    dataset: &str,
    legislatura_id: &str,
) -> Result<i64, DbError> {
    const LEGISLATURAS: &str = "SELECT count(*)::bigint AS n FROM legislatura";
    const PARTIDOS: &str = "SELECT count(*)::bigint AS n FROM partido";
    const DEPUTADOS: &str = "SELECT count(*)::bigint AS n FROM mandato WHERE legislatura_id = $1";
    const INICIATIVAS: &str = "SELECT count(*)::bigint AS n FROM iniciativa WHERE legislatura_id = $1";
    let (sql, scoped) = match dataset {
        "legislaturas" => (LEGISLATURAS, false),
        "partidos" => (PARTIDOS, false),
        "deputados" => (DEPUTADOS, true),
        "iniciativas" => (INICIATIVAS, true),
        // Unknown dataset name: a caller bug, surfaced, never a silent count
        // of some other table.
        _ => return Err(DbError::Sqlx(sqlx::Error::RowNotFound)),
    };
    let mut q = sqlx::query(sql);
    if scoped {
        q = q.bind(legislatura_id);
    }
    let row = q.fetch_one(tx).await?;
    Ok(row.get::<i64, _>("n"))
}
