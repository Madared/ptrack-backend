//! FR-2 response envelope: the only path to a 2xx body (§2, §7). Owned by t2.
//! Every 2xx is `{"data":…,"meta":{…}}` with `meta.attribution` present;
//! list endpoints add `meta.pagination`. No ad-hoc `Json(json!{…})` 2xx.

use axum::Json;
use axum::http::StatusCode;
use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::PgPool;

use crate::api::error::ApiError;
use crate::db;

/// AR dataset landing page (contract §2, FR-1/NFR-1).
pub const SOURCE_URL: &str = "https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx";
/// FR-2 freshness fallback before the first ingestion (documented sentinel).
pub const EMPTY_DATA_AS_OF: &str = "1970-01-01T00:00:00Z";

/// Attribution is the mandatory `meta.attribution` object (FR-2, §7).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Attribution {
    /// Always `"Assembleia da República"` (NFR-1).
    pub source_name: &'static str,
    /// AR open-data source URL (§2).
    pub source_url: &'static str,
    /// Ingestion timestamp of the underlying data, never request time (§7.3).
    pub data_as_of: String,
}

/// Pagination is the `meta.pagination` object of list endpoints (FR-4, §2).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Pagination {
    /// 1-based page returned.
    pub page: u32,
    /// Effective page size.
    pub page_size: u32,
    /// Total rows matching the query.
    pub total_items: i64,
    /// `ceil(total_items / page_size)`, 0 for an empty set (§2 honesty).
    pub total_pages: i64,
}

/// Meta is the envelope's `meta` object (§2): attribution always,
/// pagination only on list endpoints.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub struct Meta {
    /// Source attribution, mandatory on every 2xx (§7.1).
    pub attribution: Attribution,
    /// Page info; absent on non-list responses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination: Option<Pagination>,
}

impl Attribution {
    /// Current reads `meta.attribution` from ingestion freshness
    /// (`db::freshness::data_as_of`, decision 4) — never `now()` (§7.3).
    /// Maps DB errors per FR-3 (503 when the data layer is unreachable).
    pub async fn current(pool: &PgPool) -> Result<Self, ApiError> {
        let data_as_of = match db::data_as_of(pool).await? {
            Some(ts) => format_utc(&ts),
            None => EMPTY_DATA_AS_OF.to_string(),
        };
        Ok(Self {
            source_name: "Assembleia da República",
            source_url: SOURCE_URL,
            data_as_of,
        })
    }
}

/// Format_utc renders a contract timestamp: ISO 8601 UTC, second precision
/// (`YYYY-MM-DDTHH:MM:SSZ`, §1).
pub fn format_utc(ts: &DateTime<Utc>) -> String {
    ts.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// Ok is the 2xx constructor for single/detail payloads (§2).
pub fn ok(data: Value, attribution: Attribution) -> (StatusCode, Json<Value>) {
    envelope(data, attribution, None)
}

/// Ok_page is the 2xx constructor for list endpoints (FR-2 + FR-4).
pub fn ok_page(
    data: Value,
    attribution: Attribution,
    pagination: Pagination,
) -> (StatusCode, Json<Value>) {
    envelope(data, attribution, Some(pagination))
}

/// Json_of serializes any DTO tree into an envelope `data` value; a
/// serialization fault maps to the FR-3 500 (guard: no `unwrap` on the
/// request path). Single point shared by every live endpoint module.
pub fn json_of<T: Serialize>(value: T) -> Result<Value, ApiError> {
    serde_json::to_value(value).map_err(|_| ApiError::Internal)
}

/// Envelope is the single serialization point for 2xx bodies (§2, shared rule
/// "only api::envelope serializes meta").
fn envelope(
    data: Value,
    attribution: Attribution,
    pagination: Option<Pagination>,
) -> (StatusCode, Json<Value>) {
    let body = json!({ "data": data, "meta": Meta { attribution, pagination } });
    (StatusCode::OK, Json(body))
}

/// Assert_envelope checks the FR-2 envelope shape of a 2xx body. Shared
/// helper for the t3/t4 contract suites (spec AC1).
pub fn assert_envelope(body: &Value) {
    assert!(body.get("data").is_some(), "envelope: missing \"data\"");
    assert!(
        body.pointer("/meta/attribution").is_some(),
        "envelope: missing meta.attribution"
    );
    for key in ["source_name", "source_url", "data_as_of"] {
        assert!(
            body.pointer(&format!("/meta/attribution/{key}")).is_some(),
            "envelope: missing meta.attribution.{key}"
        );
    }
    assert_eq!(
        body.pointer("/meta/attribution/source_name")
            .map(serde_json::Value::as_str),
        Some(Some("Assembleia da República")),
        "envelope: wrong source_name"
    );
}

#[cfg(test)]
mod tests {
    use axum::Json;

    use super::{Attribution, EMPTY_DATA_AS_OF, Meta, ok, ok_page};
    use serde_json::json;

    fn attribution() -> Attribution {
        Attribution {
            source_name: "Assembleia da República",
            source_url: super::SOURCE_URL,
            data_as_of: EMPTY_DATA_AS_OF.to_string(),
        }
    }

    #[test]
    fn ok_always_carries_attribution_and_no_pagination() {
        let (_status, Json(body)) = ok(json!({"x": 1}), attribution());
        super::assert_envelope(&body);
        assert!(
            body["meta"].get("pagination").is_none(),
            "non-list 2xx must omit pagination"
        );
    }

    #[test]
    fn ok_page_includes_pagination_block() {
        let page = super::Pagination {
            page: 2,
            page_size: 25,
            total_items: 30,
            total_pages: 2,
        };
        let (_status, Json(body)) = ok_page(json!([]), attribution(), page);
        super::assert_envelope(&body);
        assert_eq!(body["meta"]["pagination"]["page"], json!(2));
    }

    #[test]
    fn meta_serializes_snake_case_keys_and_omits_absent_pagination() {
        let meta = Meta {
            attribution: attribution(),
            pagination: None,
        };
        let v = serde_json::to_value(&meta).expect("Meta serializes");
        assert!(v.get("attribution").is_some());
        assert!(
            v.get("pagination").is_none(),
            "absent pagination must not serialize"
        );
    }
}
