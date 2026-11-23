//! `api::reference` — `GET /legislaturas` (§5.1) and `GET /partidos`
//! (§5.2), implemented by t3. Neither endpoint paginates (contract:
//! `meta.pagination` absent — the collections are small), so both answer
//! through `envelope::ok` only; SQL and ordering live in `db::read::reference`.

use axum::{Json, Router};
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use serde::Serialize;
use serde_json::Value;
use sqlx::PgPool;

use crate::api::envelope::{self, Attribution};
use crate::api::error::ApiError;
use crate::db;
use crate::domain::{Legislatura, Partido};
use crate::state::AppState;

/// §5.1 row; `end_date` serializes as null while the legislature is open.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct LegislaturaDto {
    id: String,
    number: i32,
    start_date: chrono::NaiveDate,
    end_date: Option<chrono::NaiveDate>,
}

/// §5.2 row (all three fields required by contract).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct PartidoDto {
    id: String,
    acronym: String,
    name: String,
}

impl From<Legislatura> for LegislaturaDto {
    fn from(l: Legislatura) -> Self {
        Self { id: l.id, number: l.number, start_date: l.start_date, end_date: l.end_date }
    }
}

impl From<Partido> for PartidoDto {
    fn from(p: Partido) -> Self {
        Self { id: p.id, acronym: p.acronym, name: p.name }
    }
}

/// Legislaturas serves §5.1: every ingested legislature, `number DESC`.
async fn legislaturas(
    State(state): State<AppState>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let rows = db::read::reference::legislaturas(&state.pool).await?;
    list_response(&state.pool, rows.into_iter().map(LegislaturaDto::from).collect()).await
}

/// Partidos serves §5.2: the maintained party list, `acronym ASC`.
async fn partidos(State(state): State<AppState>) -> Result<(StatusCode, Json<Value>), ApiError> {
    let rows = db::read::reference::partidos(&state.pool).await?;
    list_response(&state.pool, rows.into_iter().map(PartidoDto::from).collect()).await
}

/// List_response is the shared no-pagination 2xx path (FR-2): attribution
/// read, serialize, envelope. DB faults map through FR-3 (503/500); an
/// error is returned before any body is written, so the envelope is never
/// partially emitted.
async fn list_response<T: Serialize>(
    pool: &PgPool,
    data: Vec<T>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let attribution = Attribution::current(pool).await?;
    let body = serde_json::to_value(data).map_err(|_| ApiError::Internal)?;
    Ok(envelope::ok(body, attribution))
}

/// Router declares the reference mount (`/api/v1`-relative paths, GET-only:
/// other methods reach `root_router`'s FR-3-shaped 405 fallback).
pub fn router() -> Router<AppState> {
    Router::new()
        .route("/legislaturas", get(legislaturas))
        .route("/partidos", get(partidos))
}
