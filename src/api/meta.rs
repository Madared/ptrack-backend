//! `GET /api/v1/meta` (FR-5, contract §5.9): service info, attribution,
//! per-dataset freshness, filter catalogs and searchable-field lists.
//! Owned by t2 — t4 must NOT edit this file; the catalog query lives in
//! `db::read::initiatives::filter_catalogs` (t4's file), wired in here.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;
use serde_json::Value;

use crate::api::envelope::{self, Attribution};
use crate::api::error::ApiError;
use crate::db;
use crate::db::read::initiatives::FilterCatalogs;
use crate::state::AppState;

/// Contract §5.9 `service` value.
const SERVICE: &str = "ptrack-api";
/// Contract §5.9 `api_version` value (AD-5).
const API_VERSION: &str = "v1";

/// MetaData is the §5.9 `data` payload.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct MetaData {
    service: &'static str,
    api_version: &'static str,
    attribution: Attribution,
    datasets: Vec<DatasetInfo>,
    filters: Filters,
}

/// DatasetInfo is one `datasets[]` entry (per-dataset MAX, FR-31).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct DatasetInfo {
    name: String,
    last_updated: String,
    source_url: String,
}

/// Filters publishes accepted `tipo`/`estado` values (decision 5) and the
/// `q`-searchable fields per list endpoint (Rev 2); consumers build their
/// filter/search UIs from this, never from hard-coded lists (§5.9).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct Filters {
    // Contract §5.9 publishes the wire key `iniciativas`; the Rust field is
    // English and the frozen literal is carried by serde (t1b rule 2).
    #[serde(rename = "iniciativas")]
    initiatives: InitiativeFilters,
    /// §5.9 wire keys are frozen contract literals (t1b rule 2): English Rust
    /// fields, Portuguese carried by serde.
    #[serde(rename = "iniciativas_searchable_fields")]
    initiatives_searchable_fields: [&'static str; 2],
    #[serde(rename = "deputados_searchable_fields")]
    deputies_searchable_fields: [&'static str; 1],
}

/// InitiativeFilters is the `filters.iniciativas` catalog object (wire key
/// frozen by contract §5.9).
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
struct InitiativeFilters {
    tipo: Vec<String>,
    estado: Vec<String>,
}

/// Meta serves `GET /api/v1/meta`: 200 only with a ready schema and live
/// DB (behind `api::gate`); DB errors map through FR-3 (503/500).
pub async fn meta(State(state): State<AppState>) -> Result<(StatusCode, Json<Value>), ApiError> {
    let attribution = Attribution::current(&state.pool).await?;
    let freshness = db::dataset_freshness(&state.pool).await?;
    let catalogs = db::read::initiatives::filter_catalogs(&state.pool).await?;
    let data = build_data(&attribution, &freshness, &catalogs)?;
    Ok(envelope::ok(data, attribution))
}

/// Build_data assembles the §5.9 shape (pure — unit-testable without a DB).
/// `datasets` sorts by name for a stable response surface.
fn build_data(
    attribution: &Attribution,
    freshness: &[db::DatasetFreshness],
    catalogs: &FilterCatalogs,
) -> Result<Value, ApiError> {
    let mut datasets: Vec<DatasetInfo> = freshness
        .iter()
        .map(|row| DatasetInfo {
            name: row.dataset.clone(),
            last_updated: envelope::format_utc(&row.last_updated),
            source_url: row.source_url.clone(),
        })
        .collect();
    datasets.sort_by(|a, b| a.name.cmp(&b.name));
    let data = MetaData {
        service: SERVICE,
        api_version: API_VERSION,
        attribution: attribution.clone(),
        datasets,
        filters: Filters {
            initiatives: InitiativeFilters {
                tipo: catalogs.tipo.clone(),
                estado: catalogs.estado.clone(),
            },
            initiatives_searchable_fields: ["title", "number"],
            deputies_searchable_fields: ["name"],
        },
    };
    serde_json::to_value(&data).map_err(|_| ApiError::Internal)
}

#[cfg(test)]
mod tests {
    use super::build_data;
    use crate::api::envelope::Attribution;
    use crate::db::DatasetFreshness;
    use chrono::{TimeZone, Utc};

    #[test]
    fn empty_database_yields_empty_catalogs_and_all_keys() {
        // AC4 shape half: a migrated-but-empty DB answers every §5.9 key.
        let attribution = Attribution {
            source_name: "Assembleia da República",
            source_url: envelope_source(),
            data_as_of: crate::api::envelope::EMPTY_DATA_AS_OF.to_string(),
        };
        let empty_catalogs = crate::db::read::initiatives::FilterCatalogs {
            tipo: vec![],
            estado: vec![],
        };
        let v = build_data(&attribution, &[], &empty_catalogs).expect("serializes");
        assert_eq!(v["service"], "ptrack-api");
        assert_eq!(v["api_version"], "v1");
        assert_eq!(v["attribution"]["data_as_of"], "1970-01-01T00:00:00Z");
        assert_eq!(v["datasets"], serde_json::json!([]));
        assert_eq!(v["filters"]["iniciativas"]["tipo"], serde_json::json!([]));
        assert_eq!(v["filters"]["iniciativas"]["estado"], serde_json::json!([]));
        assert_eq!(
            v["filters"]["iniciativas_searchable_fields"],
            serde_json::json!(["title", "number"])
        );
        assert_eq!(
            v["filters"]["deputados_searchable_fields"],
            serde_json::json!(["name"])
        );
    }

    #[test]
    fn datasets_sort_by_name_and_format_utc_seconds() {
        let attribution = Attribution {
            source_name: "Assembleia da República",
            source_url: envelope_source(),
            data_as_of: String::new(),
        };
        let ts = Utc.with_ymd_and_hms(2026, 11, 20, 3, 12, 44).unwrap();
        let rows = vec![
            DatasetFreshness {
                dataset: "iniciativas".into(),
                last_updated: ts,
                source_url: "u".into(),
            },
            DatasetFreshness {
                dataset: "deputados".into(),
                last_updated: ts,
                source_url: "u".into(),
            },
        ];
        let catalogs = crate::db::read::initiatives::FilterCatalogs {
            tipo: vec!["Projeto de Lei".into()],
            estado: vec!["Em votação".into()],
        };
        let v = build_data(&attribution, &rows, &catalogs).expect("serializes");
        assert_eq!(v["datasets"][0]["name"], "deputados");
        assert_eq!(v["datasets"][1]["name"], "iniciativas");
        assert_eq!(v["datasets"][0]["last_updated"], "2026-11-20T03:12:44Z");
        assert_eq!(v["filters"]["iniciativas"]["tipo"][0], "Projeto de Lei");
    }

    fn envelope_source() -> &'static str {
        crate::api::envelope::SOURCE_URL
    }
}
