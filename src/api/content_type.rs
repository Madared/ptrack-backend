//! Contract §1 content type: every JSON response body is served as
//! `application/json; charset=utf-8`. Owned by t2 (phase-6 defect D2).
//! One middleware on `root_router` rewrites the bare `application/json`
//! axum's `Json` emits, so 2xx envelopes, the FR-3 error model and every
//! fallback answer share a single fix point.

use axum::extract::Request;
use axum::http::{HeaderValue, header::CONTENT_TYPE};
use axum::middleware::Next;
use axum::response::Response;

/// The contract §1 media type for every JSON response body.
pub const JSON_UTF8: &str = "application/json; charset=utf-8";

/// Add_charset appends the UTF-8 charset parameter (contract §1) to any
/// response that carries the bare `application/json` media type. Responses
/// with no content type (e.g. the status-only `/readyz` 200, §5.10) or a
/// different media type pass through untouched, so the layer is safe on the
/// whole root router, not just `/api/v1`.
pub async fn add_charset(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    if is_bare_json(response.headers().get(CONTENT_TYPE)) {
        // from_static holds: JSON_UTF8 is an ASCII literal.
        response
            .headers_mut()
            .insert(CONTENT_TYPE, HeaderValue::from_static(JSON_UTF8));
    }
    response
}

/// Is_bare_json reports whether the header is exactly the bare media type
/// (already-parameterised values are left alone — never double-charset).
fn is_bare_json(value: Option<&HeaderValue>) -> bool {
    value.and_then(|v| v.to_str().ok()) == Some("application/json")
}

#[cfg(test)]
mod tests {
    use super::{JSON_UTF8, is_bare_json};
    use axum::http::HeaderValue;

    fn check(raw: &str) -> bool {
        let value = HeaderValue::from_str(raw).expect("valid header");
        is_bare_json(Some(&value))
    }

    #[test]
    fn only_the_bare_media_type_is_rewritten() {
        assert!(check("application/json"));
        assert!(!check("application/json; charset=utf-8"));
        assert!(!check("text/plain"));
        assert!(!is_bare_json(None));
    }

    #[test]
    fn json_utf8_is_the_contract_literal() {
        assert_eq!(JSON_UTF8, "application/json; charset=utf-8");
    }
}
