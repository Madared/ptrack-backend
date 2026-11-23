//! `db::read::deputados` — mandate list/detail reads for contract
//! §5.3/§5.4 (owned by t3). A list row is a mandate (person x legislature,
//! tech-lead decision 3); ordering is decision 2 (`number DESC, name ASC,
//! id ASC`). `?q=` is decision 1: `domain::norm` + escaped LIKE over the
//! pg_trgm-backed `name_norm` column.

use std::sync::LazyLock;

use sqlx::PgPool;

use crate::db::DbError;
use crate::domain::norm::norm;
use crate::domain::{DeputadoMandate, PartyRef};

/// MandateFilter is the AND-combined §5.3 filter set; `None` means
/// unconstrained (empty-string values arrive as `None`, t2's rule).
#[derive(Debug, Clone, Default)]
pub struct MandateFilter {
    /// Legislature id to restrict to (omitted = all ingested, FR-11).
    pub legislatura_id: Option<String>,
    /// Party id to restrict to.
    pub partido_id: Option<String>,
    /// Raw `?q=` term (normalized + escaped here, never by callers).
    pub q: Option<String>,
}

/// DeputadoDetail is the §5.4 payload: most recent mandate plus the
/// person's `source_url` (`None` when the AR published none — the api
/// layer serializes that as explicit JSON null).
pub struct DeputadoDetail {
    /// Most recent mandate (person x legislature view, decision 3).
    pub mandate: DeputadoMandate,
    /// AR biography URL, nullable in schema and wire output.
    pub source_url: Option<String>,
}

/// Person x legislature join, shared by list, count and detail (DRY: the
/// mandate shape changes in exactly one place).
const MANDATE_FROM: &str = "FROM mandato m
 JOIN deputado d ON d.id = m.deputado_id
 JOIN legislatura l ON l.id = m.legislatura_id
 LEFT JOIN partido p ON p.id = m.partido_id";

/// Shared WHERE fragment ($1 legislatura, $2 partido, $3 escaped search
/// pattern), used verbatim by list AND count — `total_items` must describe
/// the same filtered set as the page (FR-4). Only consts are interpolated
/// here; user values arrive exclusively as `$n` bindings (`.pi/STYLE.md`).
const FILTER_WHERE: &str = "WHERE ($1::text IS NULL OR m.legislatura_id = $1)
 AND ($2::text IS NULL OR m.partido_id = $2)
 AND ($3::text IS NULL OR d.name_norm LIKE '%'||$3||'%' ESCAPE '\\')";

/// Decision-2 ordering with `d.id` as the stable pagination tie-break.
static LIST_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT d.id, d.name, p.id AS party_id, p.acronym AS party_acronym,
                m.constituency, m.legislatura_id {MANDATE_FROM} {FILTER_WHERE}
         ORDER BY l.number DESC, d.name ASC, d.id ASC LIMIT $4 OFFSET $5"
    )
});

static COUNT_SQL: LazyLock<String> =
    LazyLock::new(|| format!("SELECT count(*)::bigint {MANDATE_FROM} {FILTER_WHERE}"));

static DETAIL_SQL: LazyLock<String> = LazyLock::new(|| {
    format!(
        "SELECT d.id, d.name, p.id AS party_id, p.acronym AS party_acronym,
                m.constituency, m.legislatura_id, d.source_url {MANDATE_FROM}
         WHERE m.deputado_id = $1 ORDER BY l.number DESC LIMIT 1"
    )
});

/// List_mandates returns the filtered page plus the filtered total. The
/// total is a COUNT with the identical WHERE clause (not a window
/// `COUNT(*) OVER()`): an out-of-range page must answer 200 `[]` with an
/// honest total, and a window over zero rows has none (§2).
pub async fn list_mandates(
    pool: &PgPool,
    filter: &MandateFilter,
    limit: i64,
    offset: i64,
) -> Result<(Vec<DeputadoMandate>, i64), DbError> {
    let q = filter.q.as_deref().and_then(search_pattern);
    let total = filtered_count(pool, &filter.legislatura_id, &filter.partido_id, q.as_deref()).await?;
    let rows = sqlx::query_as::<_, MandateRow>(&LIST_SQL)
        .bind(&filter.legislatura_id)
        .bind(&filter.partido_id)
        .bind(&q)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    Ok((rows.into_iter().map(DeputadoMandate::from).collect(), total))
}

/// Detail is §5.4: most recent mandate (highest `number`) + `source_url`;
/// `None` for an unknown id (the api layer answers the FR-3 `not_found`).
pub async fn detail(pool: &PgPool, id: &str) -> Result<Option<DeputadoDetail>, DbError> {
    let row = sqlx::query_as::<_, DetailRow>(&DETAIL_SQL)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(|r| DeputadoDetail { mandate: DeputadoMandate::from(r.mandate), source_url: r.source_url }))
}

/// Exists is the by_id existence check for §5.4/§5.5: unknown cad id →
/// 404; known id without votes → 200 `[]` (A3 interim serving behaviour).
pub async fn exists(pool: &PgPool, id: &str) -> Result<bool, DbError> {
    let n = sqlx::query_scalar::<_, i64>("SELECT count(*)::bigint FROM deputado WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    Ok(n > 0)
}

async fn filtered_count(
    pool: &PgPool,
    legislatura_id: &Option<String>,
    partido_id: &Option<String>,
    q: Option<&str>,
) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar::<_, i64>(&COUNT_SQL)
        .bind(legislatura_id)
        .bind(partido_id)
        .bind(q)
        .fetch_one(pool)
        .await?)
}

/// Search_pattern prepares `?q=` for the escaped LIKE: `norm()` then
/// LIKE-escaping of `\`, `%`, `_` (backslash first). Whitespace-only input
/// normalizes to `None` — absent, never an error (QA rule).
fn search_pattern(q: &str) -> Option<String> {
    let normalized = norm(q);
    if normalized.is_empty() {
        return None;
    }
    let mut out = String::with_capacity(normalized.len());
    for c in normalized.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    Some(out)
}

#[derive(sqlx::FromRow)]
struct DetailRow {
    #[sqlx(flatten)]
    mandate: MandateRow,
    source_url: Option<String>,
}

#[derive(sqlx::FromRow)]
struct MandateRow {
    id: String,
    name: String,
    party_id: Option<String>,
    party_acronym: Option<String>,
    constituency: Option<String>,
    legislatura_id: String,
}

impl From<MandateRow> for DeputadoMandate {
    fn from(r: MandateRow) -> Self {
        let party = match (r.party_id, r.party_acronym) {
            (Some(id), Some(acronym)) => Some(PartyRef { id, acronym }),
            _ => None,
        };
        Self {
            deputado_id: r.id,
            name: r.name,
            party,
            constituency: r.constituency,
            legislatura_id: r.legislatura_id,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::search_pattern;

    #[test]
    fn wildcards_and_backslash_are_escaped_after_norm() {
        // AC6 literal-substring semantics: `%`, `_`, `\` lose LIKE power.
        assert_eq!(search_pattern("%").as_deref(), Some("\\%"));
        assert_eq!(search_pattern("a_b").as_deref(), Some("a\\_b"));
        assert_eq!(search_pattern("\\").as_deref(), Some("\\\\"));
        assert_eq!(search_pattern("100%").as_deref(), Some("100\\%"));
    }

    #[test]
    fn norm_folds_case_diacritics_and_whitespace() {
        assert_eq!(search_pattern("João  DA   SILVA").as_deref(), Some("joao da silva"));
        assert_eq!(search_pattern("  ").as_deref(), None, "whitespace-only = absent");
        assert_eq!(search_pattern("").as_deref(), None);
    }
}
