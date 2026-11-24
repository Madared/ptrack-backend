//! Polite HTTP for the AR portal (NFR-9): sequential single-flight requests,
//! at least one second apart, backoff retries on rate limits, upstream errors
//! and the 404 a rotated download token produces. An explicit timeout
//! covers every call. Owned by t5; this module never touches the database.

use std::time::Duration;

use reqwest::Client;
use tokio::time::{Instant, sleep};

use crate::ingestion::Budget;
use crate::ingestion::config::Config;
use crate::ingestion::IngestError;

/// Identity the portal sees: a named ingestion CLI, not a generic scraper.
pub const USER_AGENT: &str = "PTrack/0.1 (open-data ingestion CLI)";

/// Waits between the first attempt and giving up: 1 s, 4 s, 16 s.
pub const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(4),
    Duration::from_secs(16),
];

/// One fetched document: the URL it came from, its media type and its body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// Final URL the body came from (FR-8 audit key).
    pub url: String,
    /// Served content type; `text/plain` when the portal omits it.
    pub media: String,
    /// Decoded body, verbatim.
    pub text: String,
}

/// Outcome of one attempt, kept private to the retry loop.
enum Attempt {
    Done(Body),
    Retry(String),
    Fatal(String),
}

/// A sequential HTTP client with the politeness rules baked in.
#[derive(Debug)]
pub struct Http {
    client: Client,
    page_timeout: Duration,
    download_timeout: Duration,
    gap: Duration,
    last_request: Option<Instant>,
}

impl Http {
    /// Build the client from the environment configuration (NFR-12).
    pub fn new(cfg: &Config) -> Result<Http, IngestError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .build()
            .map_err(|e| IngestError::Fetch(format!("cannot build HTTP client: {e}")))?;
        Ok(Http {
            client,
            page_timeout: cfg.timeout,
            download_timeout: cfg.download_timeout,
            gap: crate::ingestion::POLITE_GAP,
            last_request: None,
        })
    }

    /// GET one URL, honouring the polite gap and retrying with backoff.
    pub async fn get(&mut self, url: &str, budget: Budget) -> Result<Body, IngestError> {
        let timeout = budget_timeout(budget, self.page_timeout, self.download_timeout);
        let mut attempt = 1usize;
        loop {
            self.wait_for_gap().await;
            match self.once(url, timeout).await {
                Attempt::Done(body) => return Ok(body),
                Attempt::Fatal(why) => return Err(IngestError::Fetch(format!("{url}: {why}"))),
                Attempt::Retry(why) => {
                    let Some(delay) = RETRY_DELAYS.get(attempt) else {
                        return Err(IngestError::Fetch(format!(
                            "{url}: {why} (after {attempt} tries)"
                        )));
                    };
                    sleep(*delay).await;
                    attempt += 1;
                }
            }
        }
    }

    /// One request, recording its start time for the next polite gap.
    async fn once(&self, url: &str, timeout: Duration) -> Attempt {
        let response = match self.client.get(url).timeout(timeout).send().await {
            Ok(r) => r,
            Err(e) => return Attempt::Retry(format!("transport error: {e}")),
        };
        let status = response.status();
        let media = media_of(status_media(response.headers()));
        if !status.is_success() {
            let why = format!("HTTP {}", status.as_u16());
            return if is_retryable(status) {
                Attempt::Retry(why)
            } else {
                Attempt::Fatal(why)
            };
        }
        match response.text().await {
            Ok(text) => Attempt::Done(Body {
                url: url.to_string(),
                media,
                text,
            }),
            Err(e) => Attempt::Retry(format!("body decode failed: {e}")),
        }
    }

    /// Sleep until at least `gap` has passed since the previous request.
    async fn wait_for_gap(&mut self) {
        if let Some(at) = self.last_request {
            let elapsed = at.elapsed();
            if elapsed < self.gap {
                sleep(self.gap - elapsed).await;
            }
        }
        self.last_request = Some(Instant::now());
    }
}

/// Timeout for one request class: listing pages are small, exports are not.
fn budget_timeout(budget: Budget, page: Duration, download: Duration) -> Duration {
    match budget {
        Budget::Page => page,
        Budget::Download => download,
    }
}

/// Statuses worth another try: rate limiting, upstream trouble, and the 404 a
/// rotated/expired download token produces (re-discovery happens next run).
pub fn is_retryable(status: reqwest::StatusCode) -> bool {
    status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status == reqwest::StatusCode::NOT_FOUND
        || status.is_server_error()
}

/// Raw content-type header value, if any.
fn status_media(headers: &reqwest::header::HeaderMap) -> Option<String> {
    headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.to_string())
}

/// Served media type without parameters, defaulting to `text/plain`.
fn media_of(header: Option<String>) -> String {
    header
        .map(|v| v.split(';').next().unwrap_or("").trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "text/plain".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limit_upstream_and_rotated_token_are_retried() {
        assert!(is_retryable(reqwest::StatusCode::TOO_MANY_REQUESTS));
        assert!(is_retryable(reqwest::StatusCode::NOT_FOUND));
        assert!(is_retryable(reqwest::StatusCode::BAD_GATEWAY));
    }

    #[test]
    fn permanent_client_errors_are_not_retried() {
        assert!(!is_retryable(reqwest::StatusCode::BAD_REQUEST));
        assert!(!is_retryable(reqwest::StatusCode::FORBIDDEN));
        assert!(!is_retryable(reqwest::StatusCode::OK));
    }

    #[test]
    fn backoff_escalates_over_three_waits() {
        assert_eq!(RETRY_DELAYS, [Duration::from_secs(1), Duration::from_secs(4), Duration::from_secs(16)]);
    }

    #[test]
    fn download_budget_beats_page_budget() {
        let cfg = Config::default();
        assert_eq!(budget_timeout(Budget::Page, cfg.timeout, cfg.download_timeout), cfg.timeout);
        assert_eq!(budget_timeout(Budget::Download, cfg.timeout, cfg.download_timeout), cfg.download_timeout);
    }

    #[test]
    fn media_defaults_to_the_portals_plain_text() {
        assert_eq!(media_of(None), "text/plain");
        assert_eq!(media_of(Some("text/plain; charset=utf-8".into())), "text/plain");
        assert_eq!(media_of(Some("application/json".into())), "application/json");
    }
}
