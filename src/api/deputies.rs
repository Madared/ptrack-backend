//! `api::deputies` — `GET /deputados` (§5.3), `/deputados/{id}` (§5.4),
//! `/deputados/{id}/votos` (§5.5), implemented by t3. A list row is a
//! mandate (decision 3); SQL/ordering/search live in `db::read`. 2xx
//! only via `api::envelope`, non-2xx only via `ApiError`.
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
use crate::db::{self, read::deputies::MandateFilter, read::votes::VoteRow};
use crate::domain::{DeputyMandate, PartyRef};
use crate::state::AppState;

/// PartyDto is the embedded `{id, acronym}` mandate reference (§5.3).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct PartyDto {
    id: String,
    acronym: String,
}

/// DeputyDto is one §5.3 list row; `party`/`constituency` serialize as
/// explicit nulls when absent (§1 nullability).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct DeputyDto {
    id: String,
    name: String,
    party: Option<PartyDto>,
    constituency: Option<String>,
    /// §5.3 wire name is frozen contract data (t1b rule 2): English field,
    /// Portuguese literal.
    #[serde(rename = "legislatura_id")]
    legislature_id: String,
}

/// DetailDto is §5.4: the list-row fields plus `source_url` (always non-null, §1).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct DetailDto {
    #[serde(flatten)]
    mandate: DeputyDto,
    source_url: String,
}

const BIOGRAPHY_TEMPLATE: &str = "https://www.parlamento.pt/DeputadoGP/Paginas/Biografia.aspx?BID=";

/// Biography_url derives §5.4 `source_url` from the cad id at the endpoint
/// layer (AD-3): the AR publishes no per-person URL, so `deputies.source_url`
/// stays stated-only (FR-8); the opaque id is appended only while ASCII
/// alphanumeric, else the open-data page — §5.4's string is always non-null.
fn biography_url(cad_id: &str) -> String {
    if !cad_id.is_empty() && cad_id.chars().all(|c| c.is_ascii_alphanumeric()) {
        format!("{BIOGRAPHY_TEMPLATE}{cad_id}")
    } else {
        envelope::SOURCE_URL.to_string()
    }
}

/// VoteDto is one §5.5 ballot row (FR-6 vocabulary + conditional raw_vote).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct VoteDto {
    #[serde(rename = "iniciativa_id")]
    initiative_id: String,
    #[serde(rename = "iniciativa_title")]
    initiative_title: String,
    vote: String,
    raw_vote: Option<String>,
    vote_date: chrono::NaiveDate,
}

impl From<DeputyMandate> for DeputyDto {
    fn from(m: DeputyMandate) -> Self {
        let party = m.party.map(|p: PartyRef| PartyDto { id: p.id, acronym: p.acronym });
        Self { id: m.deputy_id, name: m.name, party, constituency: m.constituency, legislature_id: m.legislature_id }
    }
}

impl From<VoteRow> for VoteDto {
    fn from(r: VoteRow) -> Self {
        Self { initiative_id: r.initiative_id, initiative_title: r.initiative_title, vote: r.vote, raw_vote: r.raw_vote, vote_date: r.vote_date }
    }
}

/// DeputyQuery is the validated §5.3 query: FR-4 `PageParams` plus the
/// AND-combined filters; empty-string values are absent (t2's rule), all
/// parsing precedes any DB call.
pub struct DeputyQuery {
    /// Validated pagination (FR-4).
    pub page: PageParams,
    /// Filters for `db::read::deputies::list_mandates`.
    pub filter: MandateFilter,
}

impl<S: Send + Sync> FromRequestParts<S> for DeputyQuery {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let raw = parts.uri.query();
        let page = PageParams::from_query(raw)?;
        check_encoding(raw)?;
        let params = query_params(raw);
        let value = |key: &str| query_value(&params, key).map(str::to_owned);
        Ok(Self {
            page,
            filter: MandateFilter {
                legislature_id: value("legislatura_id"),
                party_id: value("partido_id"),
                q: value("q"),
            },
        })
    }
}

/// DeputyId is the opaque §5.4/§5.5 path parameter (AD-6); an
/// undecodable value is a malformed path parameter → 400 per §3.
pub struct DeputyId(String);
impl<S: Send + Sync> FromRequestParts<S> for DeputyId {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Path::<String>::from_request_parts(parts, state)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|_| ApiError::invalid_param("id", "malformed path parameter"))
    }
}

/// List serves §5.3: mandate rows, decision-2 ordering, real
/// `total_items` over the same filtered set (FR-4).
async fn list(
    State(state): State<AppState>,
    query: DeputyQuery,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let (rows, total) = db::read::deputies::list_mandates(
        &state.pool, &query.filter, query.page.limit(), query.page.offset())
        .await?;
    let attribution = Attribution::current(&state.pool).await?;
    let data = envelope::json_of(rows.into_iter().map(DeputyDto::from).collect::<Vec<_>>())?;
    Ok(envelope::ok_page(data, attribution, query.page.meta(total)))
}

/// Detail serves §5.4: most recent mandate + derived `source_url`; unknown id → FR-3 `not_found`.
async fn detail(
    State(state): State<AppState>,
    id: DeputyId,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let row = db::read::deputies::detail(&state.pool, &id.0).await?.ok_or(ApiError::NotFound)?;
    let source_url = biography_url(&row.mandate.deputy_id);
    let attribution = Attribution::current(&state.pool).await?;
    let dto = DetailDto { mandate: DeputyDto::from(row.mandate), source_url };
    Ok(envelope::ok(envelope::json_of(dto)?, attribution))
}

/// Votes serves §5.5: ballots across all mandates, `vote_date DESC`.
/// Unknown id → 404; known id without ballots → 200 `[]` (A3 interim).
async fn votes(
    State(state): State<AppState>,
    id: DeputyId,
    page: PageParams,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    if !db::read::deputies::exists(&state.pool, &id.0).await? {
        return Err(ApiError::NotFound);
    }
    let (rows, total) = db::read::votes::by_deputy(&state.pool, &id.0, page.limit(), page.offset()).await?;
    let attribution = Attribution::current(&state.pool).await?;
    let data = envelope::json_of(rows.into_iter().map(VoteDto::from).collect::<Vec<_>>())?;
    Ok(envelope::ok_page(data, attribution, page.meta(total)))
}

/// Router declares the deputy mount (`/api/v1`-relative, GET-only: other
/// methods reach `root_router`'s FR-3-shaped 405 fallback).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/deputados", get(list))
        .route("/deputados/{id}", get(detail))
        .route("/deputados/{id}/votos", get(votes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biography_url_derives_bid_only_for_ascii_alphanumeric_cad_ids() {
        assert_eq!(biography_url("1024"), "https://www.parlamento.pt/DeputadoGP/Paginas/Biografia.aspx?BID=1024");
        assert_eq!(biography_url("a&b"), envelope::SOURCE_URL, "reserved bytes: never parsed or encoded");
        assert_eq!(biography_url("10 24"), envelope::SOURCE_URL, "space likewise");
        assert_eq!(biography_url(""), envelope::SOURCE_URL, "empty id");
        assert_eq!(biography_url("7408\u{e7}"), envelope::SOURCE_URL, "non-ASCII id");
    }
}
