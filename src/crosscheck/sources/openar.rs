//! The polite HTTP client for openAR (NFR-9): sequential requests, a minimum
//! gap between them, bounded retries with backoff, one timeout per request,
//! and typed URL composition (FR-7 — no `format!`-built URLs).

use std::time::{Duration, Instant};

use reqwest::{Client, StatusCode, Url};

use crate::crosscheck::CheckError;

use super::parse::parse_vote;
use super::SourceVote;

/// Public API root of the independent source (FR-7: composed with `Url`, never
/// interpolated). No trailing slash: `path_segments_mut` would else emit `//`.
pub const OPENAR_API: &str = "https://api.openar.pt/v1";

/// How the tool introduces itself upstream: a named verification CLI.
pub const USER_AGENT: &str = "PTrack/0.1 (independent vote cross-check CLI)";

/// Minimum spacing between two requests to the third party (NFR-9).
pub const POLITE_GAP: Duration = Duration::from_millis(1_100);

/// Backoff before each retry (1 s, 4 s); three attempts in total (NFR-9).
pub const RETRY_DELAYS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(4)];

/// Bound on one request; detail calls answer in well under a second.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// Read-only fetcher for the independent source.
#[derive(Debug)]
pub struct OpenAr {
    client: Client,
    root: Url,
    last_request: Option<Instant>,
    /// NFR-9 pacing, injectable only for tests (production uses the consts).
    polite_gap: Duration,
    retry_delays: &'static [Duration],
}

impl OpenAr {
    /// Build the client with its own timeout (never the ingestion client).
    pub fn new() -> Result<OpenAr, CheckError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| CheckError::Unreachable(format!("cannot build HTTP client: {e}")))?;
        let root = Url::parse(OPENAR_API).map_err(|e| CheckError::Unreachable(e.to_string()))?;
        Ok(OpenAr {
            client,
            root,
            last_request: None,
            polite_gap: POLITE_GAP,
            retry_delays: &RETRY_DELAYS,
        })
    }

    /// Test-only seam: the same bounded-retry loop against a base URL and
    /// millisecond timings, so the unreachable path is proven offline, fast
    /// and deterministic (a local accept-and-close endpoint, not the network).
    #[cfg(test)]
    pub fn for_test(root: &str, gap: Duration, delays: &'static [Duration]) -> Result<OpenAr, CheckError> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| CheckError::Unreachable(format!("cannot build HTTP client: {e}")))?;
        let root = Url::parse(root).map_err(|e| CheckError::Unreachable(e.to_string()))?;
        Ok(OpenAr { client, root, last_request: None, polite_gap: gap, retry_delays: delays })
    }

    /// GET the source's record for one vote. `Ok(None)` means the source does
    /// not carry it (`not_covered`); an `Err` means it could not be asked at
    /// all (`source_unavailable`) or answered in a shape we cannot read
    /// (`parse_error`) — never a silent pass.
    pub async fn vote(&mut self, roll_call_id: &str, initiative_id: &str) -> Result<Option<SourceVote>, CheckError> {
        let url = self.vote_url(roll_call_id, initiative_id)?;
        let Some(body) = self.get(url.as_str()).await? else {
            return Ok(None);
        };
        let value: serde_json::Value = serde_json::from_str(&body)
            .map_err(|e| CheckError::Parse(format!("{url}: the source answered invalid JSON: {e}")))?;
        parse_vote(url.as_str(), &value)
    }

    /// Typed composition of one detail URL (`FR-7`): path segments and query
    /// pairs are pushed through `Url`, never interpolated into a string.
    fn vote_url(&self, roll_call_id: &str, initiative_id: &str) -> Result<Url, CheckError> {
        let mut url = self.root.clone();
        url.path_segments_mut()
            .map_err(|_| CheckError::Unreachable("the source root is not a base URL".into()))?
            .push("votacoes")
            .push(roll_call_id);
        url.query_pairs_mut().append_pair("iniciativa_id", initiative_id);
        Ok(url)
    }

    /// One sequential, spaced, bounded-retry GET. Retries cover transport
    /// failures, `429` and `5xx`; `404` is an answer (`None`), anything else is
    /// final. Exhausting the retries is an error, never a panic and never a
    /// pass (A1: a CLI may exit non-zero, it may not panic).
    async fn get(&mut self, url: &str) -> Result<Option<String>, CheckError> {
        let mut reason = String::from("no attempt made");
        for pause in self.retry_delays.iter().map(Some).chain(std::iter::once(None)) {
            self.be_polite().await;
            reason = match self.client.get(url).send().await {
                Ok(response) => match response.status() {
                    StatusCode::OK => {
                        return response.text().await.map(Some).map_err(|e| {
                            CheckError::Unreachable(format!("body read failed: {e}"))
                        });
                    }
                    StatusCode::NOT_FOUND => return Ok(None),
                    code if code == StatusCode::TOO_MANY_REQUESTS || code.is_server_error() => {
                        format!("status {}", code.as_u16())
                    }
                    code => {
                        return Err(CheckError::Unreachable(format!("unexpected status {}", code.as_u16())));
                    }
                },
                Err(e) => e.to_string(),
            };
            if let Some(sleep) = pause {
                tokio::time::sleep(*sleep).await;
            }
        }
        Err(CheckError::Unreachable(reason))
    }

    /// Keep at least `self.polite_gap` between two requests (NFR-9).
    async fn be_polite(&mut self) {
        if let Some(since) = self.last_request {
            let elapsed = since.elapsed();
            if elapsed < self.polite_gap {
                tokio::time::sleep(self.polite_gap - elapsed).await;
            }
        }
        self.last_request = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crosscheck::outcome::Outcome;
    use crate::crosscheck::{exit_code, CheckError};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    /// A local endpoint that accepts each connection and closes it without
    /// answering: a deterministic transport failure (no DNS, no firewall,
    /// no dependence on a blackholed host's timing), counted per attempt.
    #[tokio::test]
    async fn an_unreachable_source_retries_bounded_times_and_fails_loudly() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let attempts = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&attempts);
        let closer = tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                counter.fetch_add(1, Ordering::SeqCst);
                drop(socket);
            }
        });

        let root = format!("http://127.0.0.1:{port}/v1");
        let delays: &'static [Duration] = Box::leak(Box::new([Duration::from_millis(2), Duration::from_millis(2)]));
        let mut source = OpenAr::for_test(&root, Duration::from_millis(1), delays).expect("test client");
        let error = source.vote("1", "2").await.expect_err("unreachable must be an error, never a pass");
        assert!(matches!(error, CheckError::Unreachable(_)), "transport failure maps to Unreachable: {error}");
        assert_eq!(attempts.load(Ordering::SeqCst), 1 + delays.len(), "three bounded attempts, no more");
        closer.abort();
    }

    /// The measured failure becomes the `source_unavailable` report status
    /// (exit 2 per `--help`): no panic, no silent pass, both URLs printable.
    #[test]
    fn an_unreachable_verdict_reports_source_unavailable_and_exits_two() {
        let outcome = Outcome::failed(
            "XVII",
            "source_unavailable",
            CheckError::Unreachable("connection closed".into()).to_string(),
        )
        .into_report();
        assert_eq!(outcome.status, "source_unavailable");
        assert_eq!(exit_code(std::slice::from_ref(&outcome), None), 2);
        assert!(outcome.line().contains("source_unavailable"), "the operator line shows it");
        assert!(outcome.detail().is_some(), "the failure reason is auditable");
    }
}
