//! `db::read::initiatives` — initiative list/detail reads for contract
//! §5.6/§5.7 plus the §5.9 filter catalogs (catalog query by t2, reads by
//! t4; ballot reads live in `votes.rs`). Ordering is decision 2 (`number
//! DESC, last_event_date DESC NULLS LAST, id DESC`); `?q=` is decision 1:
//! escaped LIKE over the pg_trgm `title_norm`/`number_norm` columns, OR
//! across the two fields, AND with the other filters.
use std::sync::LazyLock;
use chrono::NaiveDate;
use sqlx::PgPool;
use crate::db::DbError;
use crate::domain::norm::norm;
use crate::domain::{Author, Event, Initiative};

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

/// InitiativeFilter is the AND-combined §5.6 filter set; `None` means
/// unconstrained (empty strings arrive as `None`, t2's rule). Unknown
/// `tipo`/`estado` values match nothing — 200 `[]`, never 400/404 (§5.6).
#[derive(Debug, Clone, Default)]
pub struct InitiativeFilter {
    /// Legislature id to restrict to (omitted = all ingested, FR-12).
    pub legislature_id: Option<String>,
    /// Initiative type, exact match.
    pub tipo: Option<String>,
    /// Initiative state, exact match.
    pub estado: Option<String>,
    /// Raw `?q=` term (normalized + escaped here, never by callers).
    pub q: Option<String>,
}

const SELECT: &str = "SELECT i.id, i.legislature_id, i.title, i.number, i.tipo, i.estado, i.last_event_date, i.source_url";

/// Shared WHERE ($1 legislature, $2 tipo, $3 estado, $4 escaped search
/// pattern), used verbatim by list AND count so `total_items` describes
/// the same filtered set as the page (FR-4; `$n` bindings only).
const FILTER_WHERE: &str = "WHERE ($1::text IS NULL OR i.legislature_id = $1)
 AND ($2::text IS NULL OR i.tipo = $2)
 AND ($3::text IS NULL OR i.estado = $3)
 AND ($4::text IS NULL OR i.title_norm LIKE '%'||$4||'%' ESCAPE '\\'
      OR i.number_norm LIKE '%'||$4||'%' ESCAPE '\\')";

/// Decision-2 ordering; the `number DESC` join keeps the current
/// legislature first while backfill is in flight (§5 Rev-2, FR-12).
static LIST_SQL: LazyLock<String> = LazyLock::new(|| format!(
    "{SELECT} FROM initiatives i JOIN legislatures l ON l.id = i.legislature_id {FILTER_WHERE} \
     ORDER BY l.number DESC, i.last_event_date DESC NULLS LAST, i.id DESC LIMIT $5 OFFSET $6"));
static COUNT_SQL: LazyLock<String> = LazyLock::new(|| format!("SELECT count(*)::bigint FROM initiatives i {FILTER_WHERE}"));
static DETAIL_SQL: LazyLock<String> = LazyLock::new(|| format!("{SELECT} FROM initiatives i WHERE i.id = $1"));
const AUTHORS_SQL: &str = "SELECT initiative_id, name, party_acronym
 FROM author WHERE initiative_id = ANY($1) ORDER BY initiative_id, position";

/// Chronological trail (§5.7): `date ASC, ordinal ASC`, tie-broken by the
/// deterministic event id; NULL dates sort last (Postgres ASC default —
/// the record states no date, nothing is invented, A3).
const EVENTS_SQL: &str = "SELECT event_date, tipo, descricao, ordinal
 FROM initiative_events WHERE initiative_id = $1
 ORDER BY event_date ASC, ordinal ASC, id ASC";

/// Filter_catalogs derives the §5.9 catalogs with `SELECT DISTINCT` over
/// the t1 `(tipo)`/`(estado)` indexes — no catalog table (decision 5).
pub async fn filter_catalogs(pool: &PgPool) -> Result<FilterCatalogs, DbError> {
    let tipo = sqlx::query_scalar::<_, String>("SELECT DISTINCT tipo FROM initiatives ORDER BY tipo").fetch_all(pool).await?;
    let estado = sqlx::query_scalar::<_, String>("SELECT DISTINCT estado FROM initiatives WHERE estado IS NOT NULL ORDER BY estado").fetch_all(pool).await?;
    Ok(FilterCatalogs { tipo, estado })
}

/// List returns the filtered §5.6 page (authors populated) plus the
/// filtered total. The total is a COUNT with the identical WHERE clause,
/// not a window `COUNT(*) OVER()`: an out-of-range page must answer 200
/// `[]` with an honest total, and a window over zero rows has none (§2).
pub async fn list(pool: &PgPool, filter: &InitiativeFilter, limit: i64, offset: i64) -> Result<(Vec<Initiative>, i64), DbError> {
    let q = filter.q.as_deref().and_then(search_pattern);
    let total = count(pool, &filter.legislature_id, &filter.tipo, &filter.estado, q.as_deref()).await?;
    let mut items = sqlx::query_as::<_, InitiativeRow>(&LIST_SQL)
        .bind(&filter.legislature_id).bind(&filter.tipo).bind(&filter.estado).bind(&q)
        .bind(limit).bind(offset)
        .fetch_all(pool).await?.into_iter().map(Initiative::from).collect::<Vec<_>>();
    fill_authors(pool, &mut items).await?;
    Ok((items, total))
}

/// Detail is §5.7: the initiative row with authors and events attached;
/// `None` for an unknown id (the api answers the FR-3 `not_found`). The
/// ballot tally is a separate `votes::votes_summary` read (A3 state).
pub async fn detail(pool: &PgPool, id: &str) -> Result<Option<Initiative>, DbError> {
    let owned = id.to_owned();
    let Some(mut initiative) = summary(pool, id).await?.map(Initiative::from) else { return Ok(None) };
    initiative.authors = authors(pool, std::slice::from_ref(&owned)).await?.into_iter().map(|(_, a)| a).collect();
    initiative.events = events(pool, id).await?;
    Ok(Some(initiative))
}

/// Authors reads §5.6/§5.7 author rows for a set of ids in published
/// order — one SQL round-trip per page, never an N+1 loop.
pub async fn authors(pool: &PgPool, ids: &[String]) -> Result<Vec<(String, Author)>, DbError> {
    let rows = sqlx::query_as::<_, AuthorRow>(AUTHORS_SQL).bind(ids).fetch_all(pool).await?;
    Ok(rows.into_iter().map(|r| (r.initiative_id, Author { name: r.name, party_acronym: r.party_acronym })).collect())
}

/// Events reads the §5.7 trail in chronological order (may be empty).
pub async fn events(pool: &PgPool, id: &str) -> Result<Vec<Event>, DbError> {
    Ok(sqlx::query_as::<_, EventRow>(EVENTS_SQL).bind(id).fetch_all(pool).await?.into_iter().map(Event::from).collect())
}

/// Exists is the §5.8 by_id check: unknown initiative → 404; known
/// initiative without votes → 200 `[]` (A3 interim behaviour).
pub async fn exists(pool: &PgPool, id: &str) -> Result<bool, DbError> {
    Ok(summary(pool, id).await?.is_some())
}

/// Fill_authors attaches author rows to a page, preserving `position`.
async fn fill_authors(pool: &PgPool, items: &mut [Initiative]) -> Result<(), DbError> {
    let ids = items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    let rows = authors(pool, &ids).await?;
    for item in items { item.authors = rows.iter().filter(|(id, _)| *id == item.id).map(|(_, a)| a.clone()).collect(); }
    Ok(())
}

/// Summary fetches one initiative row (shared by detail and exists).
async fn summary(pool: &PgPool, id: &str) -> Result<Option<InitiativeRow>, DbError> {
    Ok(sqlx::query_as::<_, InitiativeRow>(&DETAIL_SQL).bind(id).fetch_optional(pool).await?)
}

async fn count(pool: &PgPool, legislature_id: &Option<String>, tipo: &Option<String>, estado: &Option<String>, q: Option<&str>) -> Result<i64, DbError> {
    Ok(sqlx::query_scalar::<_, i64>(&COUNT_SQL).bind(legislature_id).bind(tipo).bind(estado).bind(q).fetch_one(pool).await?)
}

/// Search_pattern prepares `?q=` for the escaped LIKE: `norm()` then
/// LIKE-escaping of `\`, `%`, `_`; whitespace-only input is absent, never
/// an error (QA rule). Semantics equal t3's private helper; unifying the
/// two copies is a tech-lead ruling (no sibling-internals access).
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
struct InitiativeRow { id: String, legislature_id: String, title: String, number: Option<String>, tipo: String, estado: Option<String>, last_event_date: Option<NaiveDate>, source_url: Option<String> }

#[derive(sqlx::FromRow)]
struct AuthorRow { initiative_id: String, name: String, party_acronym: Option<String> }

#[derive(sqlx::FromRow)]
struct EventRow { event_date: Option<NaiveDate>, tipo: String, descricao: Option<String>, ordinal: i32 }

impl From<InitiativeRow> for Initiative {
    fn from(r: InitiativeRow) -> Self {
        Initiative { id: r.id, legislature_id: r.legislature_id, title: r.title, number: r.number,
            tipo: r.tipo, estado: r.estado, last_event_date: r.last_event_date, source_url: r.source_url,
            authors: Vec::new(), events: Vec::new() }
    }
}

impl From<EventRow> for Event {
    fn from(r: EventRow) -> Self {
        Self { date: r.event_date, kind: r.tipo, description: r.descricao, ordinal: r.ordinal }
    }
}

#[cfg(test)]
mod tests {
    use super::search_pattern;

    #[test]
    fn wildcards_and_backslash_are_escaped_after_norm() {
        // FR-30 literal-substring semantics: `%`, `_`, `\` lose LIKE power.
        assert_eq!(search_pattern("%").as_deref(), Some("\\%"));
        assert_eq!(search_pattern("a_b").as_deref(), Some("a\\_b"));
        assert_eq!(search_pattern("\\").as_deref(), Some("\\\\"));
        assert_eq!(search_pattern("100%").as_deref(), Some("100\\%"));
    }

    #[test]
    fn norm_folds_case_diacritics_and_whitespace() {
        assert_eq!(search_pattern("12/XVII").as_deref(), Some("12/xvii"));
        assert_eq!(search_pattern("União  das   FRACÇÕES").as_deref(), Some("uniao das fraccoes"));
        assert_eq!(search_pattern("  ").as_deref(), None, "whitespace-only = absent");
        assert_eq!(search_pattern("").as_deref(), None);
    }
}
