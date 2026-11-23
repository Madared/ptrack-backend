//! Owned by t3/t4 (read queries). t2 added `filter_catalogs` here because
//! `GET /api/v1/meta` (contract §5.9) needs it at mount time; t4 extends
//! this file with iniciativa reads and owns future edits to the query.

use sqlx::PgPool;

use crate::db::DbError;

/// FilterCatalogs holds the published `tipo`/`estado` value lists for
/// `/meta`: sorted distinct values across all ingested legislatures, so
/// they grow additively during t6's backfill (tech-lead decision 5).
#[derive(Debug, Clone)]
pub struct FilterCatalogs {
    /// Distinct initiative types, ascending.
    pub tipo: Vec<String>,
    /// Distinct initiative states, ascending (NULL states excluded).
    pub estado: Vec<String>,
}

/// Filter_catalogs derives the §5.9 catalogs with `SELECT DISTINCT` over
/// the t1 `(tipo)`/`(estado)` indexes — no catalog table (decision 5);
/// empty arrays before the first ingestion (AC4).
pub async fn filter_catalogs(pool: &PgPool) -> Result<FilterCatalogs, DbError> {
    let tipo =
        sqlx::query_scalar::<_, String>("SELECT DISTINCT tipo FROM iniciativa ORDER BY tipo")
            .fetch_all(pool)
            .await?;
    let estado = sqlx::query_scalar::<_, String>(
        "SELECT DISTINCT estado FROM iniciativa WHERE estado IS NOT NULL ORDER BY estado",
    )
    .fetch_all(pool)
    .await?;
    Ok(FilterCatalogs { tipo, estado })
}
