//! FR-3 error model: `ApiError` is the only producer of non-2xx bodies.
//! Owned by t2. Shape: `{"error":{"code","message","details"?}}` (§3);
//! codes are exactly `invalid_parameter`/`not_found`/`internal_error`/
//! `service_unavailable`; `details` only on 400s; never HTML.

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use serde_json::json;

use crate::db::DbError;

/// ErrorDetail is one `{field,message}` entry in a 400 `details` array.
#[derive(Debug, Clone, Serialize)]
pub struct ErrorDetail {
    /// Offending parameter name (contract English, AD-8).
    pub field: String,
    /// Constraint text, machine-checkable.
    pub message: String,
}

/// ApiError is the crate's sole non-2xx response type (FR-3). Routing all
/// errors through this enum is what makes HTML error bodies structurally
/// impossible; `message` values are Portuguese and user-displayable (FR-25).
#[derive(Debug, Clone)]
pub enum ApiError {
    /// 400 `invalid_parameter`: malformed or out-of-range parameter.
    InvalidParam {
        /// User-displayable message (FR-25).
        message: String,
        /// Per-field constraints; serialized only here (§3).
        details: Vec<ErrorDetail>,
    },
    /// 405: known path, unsupported method. FR-3 defines no dedicated code;
    /// the invalid "parameter" is the method itself. No `details`: §3
    /// restricts them to 400s.
    MethodNotAllowed,
    /// 404 `not_found`: unknown path or resource id.
    NotFound,
    /// 500 `internal_error`: unexpected failure; never leaks driver strings.
    Internal,
    /// 503 `service_unavailable`: data layer unreachable or schema pending.
    Unavailable,
}

impl ApiError {
    /// Invalid_param builds a 400 for one field with its constraint text.
    pub fn invalid_param(field: &str, constraint: &str) -> Self {
        Self::InvalidParam {
            message: format!("Parâmetro de consulta inválido: {field} ({constraint})."),
            details: vec![ErrorDetail {
                field: field.to_string(),
                message: constraint.to_string(),
            }],
        }
    }
}

/// §3 fixed messages (Portuguese, user-displayable per FR-25); the 400
/// message is dynamic (names the field).
const MSG_METHOD: &str = "Apenas o método GET é suportado neste recurso.";
const MSG_NOT_FOUND: &str = "O recurso solicitado não foi encontrado.";
const MSG_INTERNAL: &str = "Ocorreu um erro interno. Tente novamente mais tarde.";
const MSG_UNAVAILABLE: &str = "Os dados não estão disponíveis de momento. Tente novamente mais tarde.";

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message, details) = match self {
            Self::InvalidParam { message, details } => (StatusCode::BAD_REQUEST, "invalid_parameter", message, Some(details)),
            Self::MethodNotAllowed => (StatusCode::METHOD_NOT_ALLOWED, "invalid_parameter", MSG_METHOD.into(), None),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", MSG_NOT_FOUND.into(), None),
            Self::Internal => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error", MSG_INTERNAL.into(), None),
            Self::Unavailable => (StatusCode::SERVICE_UNAVAILABLE, "service_unavailable", MSG_UNAVAILABLE.into(), None),
        };
        let mut error = json!({ "code": code, "message": message });
        if let Some(details) = details {
            error["details"] = json!(details);
        }
        (status, Json(json!({ "error": error }))).into_response()
    }
}

impl From<DbError> for ApiError {
    /// Pool-acquire/connect/IO failures degrade to 503 (FR-3, NFR-10);
    /// anything else is 500 — the driver string never reaches the body (§3).
    /// `UnknownDataset` is a caller bug (500): the dataset set is fixed by the
    /// contract, so a request could never have caused it.
    fn from(err: DbError) -> Self {
        match err {
            DbError::Sqlx(ref e) if is_connectivity(e) => Self::Unavailable,
            DbError::Sqlx(_) | DbError::Migration(_) | DbError::UnknownDataset(_) => Self::Internal,
        }
    }
}

/// Is_connectivity: the sqlx error classes meaning "the data layer is not
/// answering" (A1 §5.10 semantics); everything else is an unexpected fault.
fn is_connectivity(err: &sqlx::Error) -> bool {
    matches!(
        err,
        sqlx::Error::PoolTimedOut
            | sqlx::Error::PoolClosed
            | sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
            | sqlx::Error::WorkerCrashed
    )
}

#[cfg(test)]
mod tests {
    use axum::http::{StatusCode, header::CONTENT_TYPE};
    use axum::response::IntoResponse;
    use super::ApiError;
    use crate::db::DbError;

    async fn body(err: ApiError) -> (StatusCode, serde_json::Value) {
        let response = err.into_response();
        let status = response.status();
        // Bare media type here; the §1 charset parameter is appended by
        // `content_type::add_charset` at the router layer (contract §1).
        assert_eq!(response.headers()[CONTENT_TYPE], "application/json");
        let max = usize::MAX;
        let bytes = axum::body::to_bytes(response.into_body(), max)
            .await
            .expect("body");
        assert!(!bytes.starts_with(b"<"), "no HTML bodies (§3)");
        (status, serde_json::from_slice(&bytes).expect("json"))
    }

    #[tokio::test]
    async fn invalid_param_emits_exact_fr3_shape() {
        let (status, json) = body(ApiError::invalid_param("page_size", "must be <= 100")).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(json["error"]["code"], "invalid_parameter");
        let details = serde_json::json!([{"field": "page_size", "message": "must be <= 100"}]);
        assert_eq!(json["error"]["details"], details);
    }

    #[tokio::test]
    async fn other_codes_are_code_and_message_only() {
        let cases = [
            (ApiError::NotFound, StatusCode::NOT_FOUND, "not_found"),
            (
                ApiError::Internal,
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
            ),
            (
                ApiError::Unavailable,
                StatusCode::SERVICE_UNAVAILABLE,
                "service_unavailable",
            ),
            (
                ApiError::MethodNotAllowed,
                StatusCode::METHOD_NOT_ALLOWED,
                "invalid_parameter",
            ),
        ];
        for (err, want_status, want_code) in cases {
            let (status, json) = body(err).await;
            let keys = json["error"].as_object().expect("object");
            assert_eq!((status, keys.len()), (want_status, 2), "no details on non-400: {json}");
            assert_eq!(keys["code"].as_str(), Some(want_code));
        }
    }

    #[test]
    fn db_errors_map_without_leaking_driver_strings() {
        let conn = [
            sqlx::Error::Io(std::io::Error::other("refused")),
            sqlx::Error::PoolTimedOut,
            sqlx::Error::PoolClosed,
            sqlx::Error::WorkerCrashed,
        ];
        for e in conn {
            let mapped = ApiError::from(DbError::Sqlx(e));
            assert!(matches!(mapped, ApiError::Unavailable), "connectivity maps to 503");
        }
        let leaky = DbError::Sqlx(sqlx::Error::Decode("relation does not exist".into()));
        let mapped = ApiError::from(leaky);
        assert!(matches!(mapped, ApiError::Internal), "500, driver text unexposed");
        let misguard = ApiError::from(DbError::UnknownDataset("votos".into()));
        assert!(matches!(misguard, ApiError::Internal), "a caller bug is a 500, never a 404");
    }

    #[test]
    fn unknown_dataset_error_names_the_dataset_without_a_driver_string() {
        let text = DbError::UnknownDataset("ballots".to_string()).to_string();
        assert_eq!(text, "unknown dataset: ballots");
        assert!(!text.contains("sqlx"), "{text}");
    }
}
