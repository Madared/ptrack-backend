//! `api::initiatives` — `GET /iniciativas` (§5.6), `/iniciativas/{id}`
//! (§5.7), `/iniciativas/{id}/votos` (§5.8), implemented by t4. Filters,
//! ordering and search live in `db::read::initiatives`, ballot reads in
//! `db::read::votes` (A3: the tally counts only ballots the AR stated —
//! party-level data never reaches this layer). 2xx only via
//! `api::envelope`, non-2xx only via `ApiError`.

use axum::{Json, Router};
use axum::extract::{FromRequestParts, Path, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::routing::get;
use serde::Serialize;
use serde_json::Value;

use crate::api::envelope::{self, Attribution};
use crate::api::error::ApiError;
use crate::api::pagination::{PageParams, check_encoding, query_params, query_value};
use crate::db::{self, read::initiatives::InitiativeFilter, read::votes::InitiativeVoteRow};
use crate::domain::{Author, Event, Initiative};
use crate::state::AppState;

/// AuthorDto is one embedded §5.6/§5.7 author; `party_acronym` is the
/// published acronym, serialized as null when the record omits it.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct AuthorDto { name: String, party_acronym: Option<String> }

/// InitiativeDto is one §5.6 list row. No chamber field (NFR-7);
/// `estado`/`last_event_date`/`source_url` serialize as explicit nulls
/// when unrecorded (§1); `authors` is always present, possibly `[]`.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct InitiativeDto { id: String, title: String, tipo: String, estado: Option<String>, #[serde(rename = "legislatura_id")] legislature_id: String, authors: Vec<AuthorDto>, last_event_date: Option<chrono::NaiveDate>, source_url: Option<String> }

/// EventDto is one §5.7 trail event; `date`/`descricao` are null when the
/// AR states neither (A3: null, never an invented value).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct EventDto { date: Option<chrono::NaiveDate>, tipo: String, descricao: Option<String> }

/// VotesSummaryDto is the §5.7 tally (FR-6 keys). §5.7 marks the field
/// optional; t4 serializes the no-ballot case as explicit `null` (item
/// ruling), never as a zeroed object the record does not state (A3).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct VotesSummaryDto { favorable: i64, against: i64, abstention: i64, absent: i64, other: i64 }

/// DetailDto is §5.7: the list-row fields plus `events` and `votes_summary`.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct DetailDto { #[serde(flatten)] initiative: InitiativeDto, events: Vec<EventDto>, votes_summary: Option<VotesSummaryDto> }

/// VoteDto is one §5.8 ballot row (FR-6 vocabulary, `raw_vote` only with
/// `other`, vote-time party nullable per the §5.8 note). `vote_date` is
/// never null: `roll_calls.vote_date` is NOT NULL in the schema, and a
/// raw-source-missing date is an ingestion-side default (t5/t6).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct VoteDto { #[serde(rename = "deputado_id")] deputy_id: String, #[serde(rename = "deputado_name")] deputy_name: String, party_acronym: Option<String>, vote: String, raw_vote: Option<String>, vote_date: chrono::NaiveDate }

impl From<(&Initiative, &[Author])> for InitiativeDto {
    fn from((i, authors): (&Initiative, &[Author])) -> Self {
        Self { id: i.id.clone(), title: i.title.clone(), tipo: i.tipo.clone(), estado: i.estado.clone(),
            legislature_id: i.legislature_id.clone(), authors: authors.iter().map(AuthorDto::from).collect(),
            last_event_date: i.last_event_date, source_url: i.source_url.clone() }
    }
}

impl From<&Author> for AuthorDto {
    fn from(a: &Author) -> Self {
        Self { name: a.name.clone(), party_acronym: a.party_acronym.clone() }
    }
}

impl From<&Event> for EventDto {
    fn from(e: &Event) -> Self {
        Self { date: e.date, tipo: e.kind.clone(), descricao: e.description.clone() }
    }
}

impl From<db::read::votes::VotesSummary> for VotesSummaryDto {
    fn from(s: db::read::votes::VotesSummary) -> Self {
        Self { favorable: s.favorable, against: s.against, abstention: s.abstention, absent: s.absent, other: s.other }
    }
}

impl From<InitiativeVoteRow> for VoteDto {
    fn from(r: InitiativeVoteRow) -> Self {
        Self { deputy_id: r.deputy_id, deputy_name: r.deputy_name, party_acronym: r.party_acronym, vote: r.vote, raw_vote: r.raw_vote, vote_date: r.vote_date }
    }
}

/// InitiativeQuery is the validated §5.6 query: FR-4 `PageParams` plus
/// the AND-combined filters; empty values are absent (t2's rule), all
/// parsing precedes any DB call.
pub struct InitiativeQuery {
    /// Validated pagination (FR-4).
    pub page: PageParams,
    /// Filters for `db::read::initiatives::list`.
    pub filter: InitiativeFilter,
}

impl<S: Send + Sync> FromRequestParts<S> for InitiativeQuery {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let raw = parts.uri.query();
        let page = PageParams::from_query(raw)?;
        check_encoding(raw)?;
        let params = query_params(raw);
        let value = |key: &str| query_value(&params, key).map(str::to_owned);
        let filter = InitiativeFilter { legislature_id: value("legislatura_id"), tipo: value("tipo"), estado: value("estado"), q: value("q") };
        Ok(Self { page, filter })
    }
}

/// InitiativeId is the opaque §5.7/§5.8 path parameter (AD-6); an
/// undecodable value is a malformed path parameter → 400 per §3.
pub struct InitiativeId(String);

impl<S: Send + Sync> FromRequestParts<S> for InitiativeId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Path::<String>::from_request_parts(parts, state)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|_| ApiError::invalid_param("id", "malformed path parameter"))
    }
}

/// List serves §5.6: `legislatura_id`/`tipo`/`estado`/`q` AND-combined,
/// decision-2 order, authors embedded, honest totals (FR-4).
async fn list(
    State(state): State<AppState>,
    query: InitiativeQuery,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let (rows, total) = db::read::initiatives::list(&state.pool, &query.filter, query.page.limit(), query.page.offset()).await?;
    let attribution = Attribution::current(&state.pool).await?;
    let data = rows.iter().map(|i| InitiativeDto::from((i, i.authors.as_slice()))).collect::<Vec<_>>();
    Ok(envelope::ok_page(envelope::json_of(data)?, attribution, query.page.meta(total)))
}

/// Detail serves §5.7: list fields + chronological `events` +
/// `votes_summary` (explicit `null` without roll-call votes, A3).
/// Unknown id → FR-3 `not_found`. No `meta.pagination` (§5.7).
async fn detail(
    State(state): State<AppState>,
    id: InitiativeId,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let row = db::read::initiatives::detail(&state.pool, &id.0).await?.ok_or(ApiError::NotFound)?;
    let summary = db::read::votes::votes_summary(&state.pool, &id.0).await?;
    let attribution = Attribution::current(&state.pool).await?;
    let data = DetailDto {
        initiative: InitiativeDto::from((&row, row.authors.as_slice())),
        events: row.events.iter().map(EventDto::from).collect(),
        votes_summary: summary.map(VotesSummaryDto::from),
    };
    Ok(envelope::ok(envelope::json_of(data)?, attribution))
}

/// Votes serves §5.8: every stated ballot across the initiative's
/// `roll_calls` rows, `deputy_name ASC`. Unknown id → 404; known id
/// without roll-call votes → 200 `[]` (A3 interim serving behaviour).
async fn votes(
    State(state): State<AppState>,
    id: InitiativeId,
    page: PageParams,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !db::read::initiatives::exists(&state.pool, &id.0).await? {
        return Err(ApiError::NotFound);
    }
    let (rows, total) = db::read::votes::by_initiative(&state.pool, &id.0, page.limit(), page.offset()).await?;
    let attribution = Attribution::current(&state.pool).await?;
    Ok(envelope::ok_page(envelope::json_of(rows.into_iter().map(VoteDto::from).collect::<Vec<_>>())?, attribution, page.meta(total)))
}

/// Router declares the initiative mount (`/api/v1`-relative, GET-only:
/// other methods reach `root_router`'s FR-3-shaped 405 fallback; the t2
/// `any(...)` stub bodies are replaced here, this file only).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/iniciativas", get(list))
        .route("/iniciativas/{id}", get(detail))
        .route("/iniciativas/{id}/votos", get(votes))
}
