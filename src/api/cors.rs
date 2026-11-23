//! GET-only CORS for the frontend dev origin (contract §1). Owned by t2.
//! A read-only public API grants no credentials and no write methods; the
//! allowed origin is env-configurable so deployments can point at the real
//! frontend host without a rebuild (NFR-12).

use std::env;
use std::time::Duration;

use axum::http::{HeaderName, HeaderValue, Method};
use tower_http::cors::{AllowOrigin, CorsLayer};

/// Env var naming the allowed frontend origin.
pub const FRONTEND_ORIGIN_ENV: &str = "PTRACK_FRONTEND_ORIGIN";
/// Default: the ptrack-frontend dev server origin.
pub const DEFAULT_FRONTEND_ORIGIN: &str = "http://localhost:4200";

/// Frontend_origin resolves the configured origin from the environment.
pub fn frontend_origin() -> String {
    match env::var(FRONTEND_ORIGIN_ENV) {
        Ok(origin) if !origin.is_empty() => origin,
        _ => DEFAULT_FRONTEND_ORIGIN.to_string(),
    }
}

/// Layer builds the CORS middleware: the configured origin only, `GET`
/// (plus the `OPTIONS` preflight the layer answers itself), `content-type`
/// header, no credentials (§1 — consumers must not depend on credentials).
///
/// Never fails: an origin that is not a valid header value logs a warning
/// and falls back to the default dev origin — the server keeps serving
/// with correct (if not the intended) CORS rather than dying at boot,
/// which is the A1 posture for config problems too.
pub fn layer() -> CorsLayer {
    let origin = frontend_origin();
    match HeaderValue::try_from(origin.as_str()) {
        Ok(value) => cors(value),
        Err(_) => {
            eprintln!(
                "WARN {FRONTEND_ORIGIN_ENV}={origin:?} is not a valid header value; using {DEFAULT_FRONTEND_ORIGIN}"
            );
            // The default is a checked ASCII literal, so `from_static` holds.
            cors(HeaderValue::from_static(DEFAULT_FRONTEND_ORIGIN))
        }
    }
}

/// Cors assembles the layer body for an already-validated origin value.
/// `AllowOrigin::predicate` mirrors the request's Origin ONLY when it
/// equals the configured one: foreign or absent origins get no
/// `access-control-allow-origin` (tower-http's constant form would emit it
/// unconditionally, which the spec forbids).
fn cors(origin: HeaderValue) -> CorsLayer {
    let configured = origin.clone();
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |candidate, _parts| {
            *candidate == configured
        }))
        .allow_methods([Method::GET])
        .allow_headers([HeaderName::from_static("content-type")])
        .max_age(Duration::from_secs(600))
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_FRONTEND_ORIGIN, frontend_origin, layer};
    use axum::http::HeaderValue;

    #[test]
    fn default_origin_is_the_frontend_dev_server() {
        // Only asserted when the env var is unset (the CI/local case);
        // tests never mutate env (t9's parallel-safety rule).
        if std::env::var(super::FRONTEND_ORIGIN_ENV).is_err() {
            assert_eq!(frontend_origin(), DEFAULT_FRONTEND_ORIGIN);
        }
    }

    #[test]
    fn layer_builds_without_panicking() {
        let _ = layer();
    }

    #[test]
    fn header_injection_shapes_are_not_valid_origins() {
        // Why the fallback exists: CR/LF/NUL must never become an origin
        // (header injection); ordinary characters (incl. spaces) are valid
        // header values and are passed through as configured.
        assert!(HeaderValue::try_from("http://ok\r\nX-Injected: 1").is_err());
        assert!(HeaderValue::try_from("http://ok\nGET /").is_err());
        assert!(HeaderValue::try_from("http://ok\0").is_err());
    }
}
