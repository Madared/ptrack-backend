//! Raw-cache-backed fetching (FR-8, NFR-9): every fetched body — including one
//! that later fails to parse — is stored with its exact source URL and fetch
//! timestamp, so a re-run can reuse a fresh payload instead of hitting the
//! portal again. Owned by t5.

use std::collections::HashMap;

use chrono::{Duration as Span, Utc};
use sqlx::PgPool;

use crate::db::raw_cache::{self, redact_export_url};
use crate::ingestion::fetch::{Body, Http};
use crate::ingestion::{Budget, IngestError, Source, config::Config, config::Retention};

/// `raw_fetch.dataset` prefix for scraped listing pages, so they never shadow
/// a dataset export in the audit trail.
pub const LISTING_PREFIX: &str = "listing:";

/// A polite, audited, single-flight fetcher over the AR portal.
#[derive(Debug)]
pub struct Cache {
    http: Http,
    cfg: Config,
    pool: PgPool,
    /// One URL is fetched at most once per run: the InformacaoBase payload
    /// feeds three served datasets, the listings feed all of them.
    memo: HashMap<String, Body>,
}

impl Cache {
    /// Build the fetcher. Fails only when the HTTP client cannot be built.
    pub fn new(cfg: Config, pool: &PgPool) -> Result<Cache, IngestError> {
        Ok(Cache {
            http: Http::new(&cfg)?,
            cfg,
            pool: pool.clone(),
            memo: HashMap::new(),
        })
    }

    /// Portal page where discovery starts (env-only, NFR-12).
    pub fn index_url(&self) -> String {
        self.cfg.base_url.clone()
    }

    /// Scrape or reuse a `DA*.aspx` listing page, scoped when it is the
    /// folder listing of one legislature (its URL carries a rotating token).
    pub async fn page(&mut self, url: &str, scope: Option<&str>) -> Result<Body, IngestError> {
        let label = format!("{LISTING_PREFIX}{}", leaf(url));
        self.document(url, &label, scope, Budget::Page).await
    }

    /// Fetch or reuse a dataset export body, scoped to its legislature.
    pub async fn payload(
        &mut self,
        url: &str,
        source: Source,
        legislature_id: Option<&str>,
    ) -> Result<Body, IngestError> {
        self.document(url, source.as_str(), legislature_id, Budget::Download)
            .await
    }

    /// Apply the `PTRACK_RAW_RETENTION` policy after a successful run.
    pub async fn prune(&self) -> Result<u64, IngestError> {
        let days = match self.cfg.raw_retention {
            Retention::KeepAll => None,
            Retention::Days(days) => Some(days),
        };
        Ok(raw_cache::prune_raw_cache(&self.pool, days).await?)
    }

    /// NFR-9 run gate: may this dataset be ingested again yet? `Err` carries
    /// the refusal reason (the last success timestamp) for the CLI log; the
    /// caller must refuse BEFORE any discovery or HTTP happens.
    pub async fn check_interval(&self, dataset: &str, force: bool) -> Result<(), IngestError> {
        if force {
            return Ok(());
        }
        // Interval validated first: a configuration fault fails the run before
        // any DB read or HTTP, never silently opening the gate (NFR-9).
        let min = self.interval()?;
        let last = crate::db::freshness::last_success_at(&self.pool, dataset).await?;
        if crate::db::freshness::interval_blocks(last, Utc::now(), min) {
            let at = last.unwrap_or_else(Utc::now);
            return Err(IngestError::Fetch(format!(
                "{dataset} was ingested at {} , inside the {} h minimum interval (NFR-9): use --force",
                at.to_rfc3339(),
                min.num_hours()
            )));
        }
        Ok(())
    }

    /// The configured NFR-9 interval as a chrono span. A value too large for
    /// the span type is a configuration fault and fails the run: silently
    /// dropping the interval would open the gate and let one run hammer the
    /// portal (NFR-9), which is exactly what the gate exists to prevent.
    fn interval(&self) -> Result<Span, IngestError> {
        Span::from_std(self.cfg.min_interval)
            .map_err(|e| IngestError::Config(format!("PTRACK_INGEST_MIN_INTERVAL_HOURS is out of range: {e}")))
    }

    /// Memo, then fresh raw cache, then HTTP plus the audit store.
    async fn document(
        &mut self,
        url: &str,
        dataset: &str,
        legislature_id: Option<&str>,
        budget: Budget,
    ) -> Result<Body, IngestError> {
        if let Some(hit) = self.memo.get(url) {
            return Ok(hit.clone());
        }
        if let Some(hit) = self.cached(dataset, legislature_id).await? {
            self.memo.insert(url.to_string(), hit.clone());
            return Ok(hit);
        }
        let mut body = self.http.get(url, budget).await?;
        body.url = redact_export_url(&body.url); // capture-time: live tokens never stored or served
        // Stored before parsing: a payload that fails to parse stays auditable
        // (FR-8), and the export URL of a failed run is still on record.
        raw_cache::store_raw_fetch(
            &self.pool,
            dataset,
            legislature_id,
            &body.url,
            &body.media,
            &body.text,
        )
        .await?;
        self.memo.insert(url.to_string(), body.clone());
        Ok(body)
    }

    /// Cached body inside the run interval, per label + scope. Export and
    /// folder-listing URLs rotate every run, so the reuse key is the
    /// (family, legislature) pair the row was stored under — that is what
    /// keeps a second run off the network (NFR-9).
    async fn cached(&self, dataset: &str, legislature_id: Option<&str>) -> Result<Option<Body>, IngestError> {
        let window = self.interval()?;
        let row = raw_cache::fresh_raw_within(&self.pool, dataset, legislature_id, window, Utc::now()).await?;
        Ok(row.map(|r| Body {
            url: redact_export_url(&r.source_url),
            media: r.media,
            text: r.payload,
        }))
    }
}

/// Last path segment of a URL, used as the listing cache label.
fn leaf(url: &str) -> String {
    url.rsplit('/')
        .next()
        .map(|s| s.split('?').next().unwrap_or(s).to_string())
        .unwrap_or_else(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn listing_labels_cannot_collide_with_export_labels() {
        assert!(format!("{LISTING_PREFIX}DAIniciativas.aspx").starts_with(LISTING_PREFIX));
        assert!(!Source::Initiatives.as_str().starts_with(LISTING_PREFIX));
    }

    #[test]
    fn leaf_strips_the_rotating_query_string() {
        assert_eq!(leaf("https://x.invalid/Cidadania/Paginas/DAIniciativas.aspx?t=AA&Path=BB"), "DAIniciativas.aspx");
    }

    #[test]
    fn capture_time_redaction_fakes_the_rotating_path_token() {
        let live = "https://app.parlamento.pt/webutils/docs/doc.txt?path=ROTATING-TOKEN&fich=X_json.txt";
        assert_eq!(redact_export_url(live), "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=X_json.txt", "token in, FAKE out");
    }

    /// The NFR-9 gate must fail loud on an unrepresentable interval, never
    /// answer Ok: a silent pass would let one run hammer the portal.
    #[tokio::test]
    async fn an_unrepresentable_interval_refuses_the_run() {
        let cfg = Config {
            min_interval: Duration::from_secs(u64::MAX),
            ..Config::default()
        };
        // Lazy pool: nothing connects, the interval fault must come first.
        let pool = sqlx::PgPool::connect_lazy("postgres://127.0.0.1:1/none").expect("lazy pool");
        let cache = Cache::new(cfg, &pool).expect("client");
        let err = cache
            .check_interval("iniciativas", false)
            .await
            .expect_err("an unrepresentable interval is an error, not a pass");
        assert!(matches!(err, IngestError::Config(_)), "{err}");
    }
}
