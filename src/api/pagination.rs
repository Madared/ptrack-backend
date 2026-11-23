//! FR-4 pagination: validated `page`/`page_size` plus the query-decoding
//! helpers every list endpoint (t3/t4) reuses. Owned by t2.
//! Defaults 1/25, cap 100, 1-based; out-of-range page is 200 `[]` (§2).

use crate::api::{envelope::Pagination, error::ApiError};
use axum::{extract::FromRequestParts, http::request::Parts};
use std::collections::HashMap;

/// Default 1-based page index (§2).
pub const DEFAULT_PAGE: u32 = 1;
/// Default page size (§2).
pub const DEFAULT_PAGE_SIZE: u32 = 25;
/// Maximum page size; beyond it a 400 (FR-4, NFR-8 cap).
pub const MAX_PAGE_SIZE: u32 = 100;

/// PageParams is a validated `page`/`page_size` pair (§2 pagination).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageParams {
    /// 1-based page index (no upper bound: out-of-range → 200 `[]`).
    pub page: u32,
    /// Rows per page, always `1..=100`.
    pub page_size: u32,
}

impl PageParams {
    /// From_query validates raw query values; absent keys take the contract
    /// defaults. Non-numeric, `< 1`, or `> 100` (size) → 400 with
    /// `details[].field` naming the offending parameter (FR-3).
    pub fn from_query(raw: Option<&str>) -> Result<Self, ApiError> {
        let params = query_params(raw);
        let page = parse_uint(&params, "page", DEFAULT_PAGE)?;
        let size = parse_uint(&params, "page_size", DEFAULT_PAGE_SIZE)?;
        if page < 1 {
            return Err(ApiError::invalid_param("page", "must be >= 1"));
        }
        if size < 1 {
            return Err(ApiError::invalid_param("page_size", "must be >= 1"));
        }
        if size > MAX_PAGE_SIZE {
            return Err(ApiError::invalid_param("page_size", "must be <= 100"));
        }
        Ok(Self { page, page_size: size })
    }

    /// Offset is the SQL `OFFSET` for the requested page.
    pub fn offset(&self) -> i64 {
        (self.page as i64 - 1) * self.limit()
    }

    /// Limit is the SQL `LIMIT` (the validated page size).
    pub fn limit(&self) -> i64 {
        self.page_size as i64
    }

    /// Meta builds `meta.pagination` for a result count: total_pages is
    /// `ceil(total_items / page_size)`, 0 for an empty set (§2 honesty).
    pub fn meta(&self, total_items: i64) -> Pagination {
        let size = i64::from(self.page_size);
        let total_pages = if total_items < 1 { 0 } else { (total_items + size - 1) / size };
        Pagination {
            page: self.page,
            page_size: self.page_size,
            total_items,
            total_pages,
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for PageParams {
    type Rejection = ApiError;

    /// Rejection is FR-3-shaped: a bad query parameter here is a 400
    /// `invalid_parameter`, never axum's plain-text rejection.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Self::from_query(parts.uri.query())
    }
}

/// Query_params percent-decodes a raw query string into pairs. Unknown keys
/// are preserved (t3/t4 read their own filters from the same map).
pub fn query_params(raw: Option<&str>) -> HashMap<String, String> {
    let mut params = HashMap::new();
    let Some(raw) = raw else { return params };
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = match pair.split_once('=') {
            Some(kv) => kv,
            None => (pair, ""),
        };
        params.insert(percent_decode(key), percent_decode(value));
    }
    params
}

/// Query_value reads one decoded parameter; empty strings count as absent
/// (t3 spec: `?partido_id=` behaves like the filter not being sent).
pub fn query_value<'a>(params: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    params.get(key).map(String::as_str).filter(|v| !v.is_empty())
}

/// Parse_uint reads one integer parameter, defaulting when absent.
fn parse_uint(params: &HashMap<String, String>, key: &str, default: u32) -> Result<u32, ApiError> {
    let Some(raw) = params.get(key) else { return Ok(default) };
    match raw.parse::<u32>() {
        Ok(v) => Ok(v),
        // Negatives land here too; the constraint text covers both cases.
        Err(_) => Err(ApiError::invalid_param(key, "must be an integer >= 1")),
    }
}

/// Percent_decode decodes `%XX` escapes; malformed escapes stay verbatim
/// (→ 400, never 500); stray non-UTF-8 bytes become U+FFFD, no panic.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(byte) = u8::from_str_radix(&value[i + 1..i + 3], 16) {
                out.push(byte);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{ApiError, DEFAULT_PAGE, DEFAULT_PAGE_SIZE, PageParams};

    /// The rejection details of a bad query as `(field, message)`.
    fn reject(query: &str) -> (String, String) {
        let err = PageParams::from_query(Some(query)).expect_err("must reject");
        let ApiError::InvalidParam { details, .. } = err else {
            panic!("expected InvalidParam for {query}");
        };
        (details[0].field.clone(), details[0].message.clone())
    }

    #[test]
    fn defaults_apply_when_absent_or_unrelated() {
        for query in [None, Some("q=silva")] {
            let p = PageParams::from_query(query).expect("defaults");
            assert_eq!((p.page, p.page_size), (DEFAULT_PAGE, DEFAULT_PAGE_SIZE));
        }
    }

    #[test]
    fn rejection_matrix() {
        // %ZZ1 passes the decoder verbatim and hits the numeric check: 400,
        // never 500 (t3's malformed-encoding path reuses this decoder).
        let cases = [
            ("page_size=101", "page_size", "must be <= 100"),
            ("page_size=0", "page_size", "must be >= 1"),
            ("page=0", "page", "must be >= 1"),
            ("page_size=-1", "page_size", "must be an integer >= 1"),
            ("page=abc", "page", "must be an integer >= 1"),
            ("page=%ZZ1", "page", "must be an integer >= 1"),
        ];
        for (query, field, message) in cases {
            assert_eq!(reject(query), (field.to_owned(), message.to_owned()), "{query}");
        }
    }

    #[test]
    fn acceptance_matrix_includes_huge_pages() {
        // `page` is unbounded (out-of-range lists answer 200 [] per §2; the
        // t2 stubs 404 — see api_contract).
        let cases = [("", (1, 25)), ("page_size=100", (1, 100)), ("page=999999", (999999, 25))];
        for (query, want) in cases {
            let p = PageParams::from_query(Some(query)).expect(query);
            assert_eq!((p.page, p.page_size), want, "{query}");
        }
    }

    #[test]
    fn offset_limit_and_meta_totals() {
        let p = PageParams::from_query(Some("page=3&page_size=25")).expect("valid");
        assert_eq!((p.offset(), p.limit()), (50, 25));
        assert_eq!((p.meta(0).total_items, p.meta(0).total_pages), (0, 0));
        assert_eq!(p.meta(230).total_pages, 10);
        assert_eq!(p.meta(51).total_pages, 3, "ceil");
    }

    #[test]
    fn decoding_helpers() {
        let params = super::query_params(Some("q=a%20b&partido_id=&x=1"));
        assert_eq!(super::query_value(&params, "q"), Some("a b"));
        assert_eq!(super::query_value(&params, "partido_id"), None);
        assert_eq!(super::query_value(&params, "missing"), None);
    }
}
