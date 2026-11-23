//! Env-only ingestion configuration (NFR-12). No credential is read or
//! defaulted here: the DSN belongs to `db::pool`, which `create_pool` calls
//! from the CLI. Every value has a documented default except none.

use std::env;
use std::time::Duration;

use crate::ingestion::IngestError;

/// Official open-data portal page: the only AR address baked into the code
/// (FR-7 forbids baking anything beyond a portal page path).
pub const DEFAULT_AR_BASE_URL: &str = "https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx";

/// Portal page requests: generous for SharePoint, tight enough to fail fast.
pub const DEFAULT_TIMEOUT_SECS: u64 = 30;

/// One dataset export. The live current-legislature `Iniciativas` payload is
/// ~100 MB and needs minutes on the portal's own link, so the page default
/// above is not enough: 30 s would make the largest dataset unrunnable.
/// Recorded as a format discovery (see `docs/notes/vote-source-gap.md`).
pub const DEFAULT_DOWNLOAD_TIMEOUT_SECS: u64 = 900;

/// NFR-9 default run interval.
pub const DEFAULT_MIN_INTERVAL_HOURS: u64 = 24;

/// Raw-cache retention policy from `PTRACK_RAW_RETENTION`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retention {
    /// Keep every cached payload (default: the audit trail is complete).
    KeepAll,
    /// Drop cached payloads older than this many days.
    Days(i32),
}

/// Everything the ingestion binary reads from the environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Portal page where discovery starts.
    pub base_url: String,
    /// Request timeout for `DA*.aspx` listing pages.
    pub timeout: Duration,
    /// Request timeout for dataset export bodies.
    pub download_timeout: Duration,
    /// Minimum interval between two successful runs of one dataset (NFR-9).
    pub min_interval: Duration,
    /// `raw_fetch` retention policy.
    pub raw_retention: Retention,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            base_url: DEFAULT_AR_BASE_URL.to_string(),
            timeout: Duration::from_secs(DEFAULT_TIMEOUT_SECS),
            download_timeout: Duration::from_secs(DEFAULT_DOWNLOAD_TIMEOUT_SECS),
            min_interval: Duration::from_secs(DEFAULT_MIN_INTERVAL_HOURS * 3_600),
            raw_retention: Retention::KeepAll,
        }
    }
}

impl Config {
    /// Read the configuration from the environment, applying the documented
    /// defaults. A malformed number is an error, never a silent fallback.
    pub fn from_env() -> Result<Config, IngestError> {
        let mut cfg = Config::default();
        if let Some(url) = non_empty("PTRACK_AR_BASE_URL")? {
            cfg.base_url = url;
        }
        cfg.timeout = Duration::from_secs(secs("PTRACK_INGEST_TIMEOUT_SECS", DEFAULT_TIMEOUT_SECS)?);
        cfg.download_timeout = Duration::from_secs(secs(
            "PTRACK_INGEST_DOWNLOAD_TIMEOUT_SECS",
            DEFAULT_DOWNLOAD_TIMEOUT_SECS,
        )?);
        let hours = secs("PTRACK_INGEST_MIN_INTERVAL_HOURS", DEFAULT_MIN_INTERVAL_HOURS)?;
        cfg.min_interval = Duration::from_secs(hours * 3_600);
        cfg.raw_retention = retention(non_empty("PTRACK_RAW_RETENTION")?.as_deref())?;
        Ok(cfg)
    }
}

/// Retention parser: `keep-all`/`all` (default) or a positive day count.
fn retention(value: Option<&str>) -> Result<Retention, IngestError> {
    match value {
        None | Some("keep-all") | Some("all") => Ok(Retention::KeepAll),
        Some(days) => days
            .parse::<i32>()
            .ok()
            .filter(|d| *d > 0)
            .map(Retention::Days)
            .ok_or_else(|| IngestError::Config(format!("PTRACK_RAW_RETENTION must be keep-all or a positive day count, got {days}"))),
    }
}

/// Positive integer seconds from an env var, or the default.
fn secs(key: &str, default: u64) -> Result<u64, IngestError> {
    match non_empty(key)? {
        None => Ok(default),
        Some(raw) => raw
            .parse::<u64>()
            .ok()
            .filter(|v| *v > 0)
            .ok_or_else(|| IngestError::Config(format!("{key} must be a positive number of seconds, got {raw}"))),
    }
}

/// Non-empty env string: set-but-blank means "use the default".
fn non_empty(key: &str) -> Result<Option<String>, IngestError> {
    Ok(match env::var(key) {
        Ok(v) if v.trim().is_empty() => None,
        Ok(v) => Some(v.trim().to_string()),
        Err(_) => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_polite_and_complete() {
        let cfg = Config::default();
        assert_eq!(cfg.base_url, DEFAULT_AR_BASE_URL);
        assert_eq!(cfg.timeout, Duration::from_secs(30));
        assert_eq!(cfg.min_interval, Duration::from_secs(24 * 3_600));
        assert_eq!(cfg.raw_retention, Retention::KeepAll);
        assert!(!cfg.base_url.contains("password"));
    }

    #[test]
    fn retention_accepts_days_and_keep_all() {
        assert_eq!(retention(None).unwrap(), Retention::KeepAll);
        assert_eq!(retention(Some("keep-all")).unwrap(), Retention::KeepAll);
        assert_eq!(retention(Some("30")).unwrap(), Retention::Days(30));
        assert!(matches!(retention(Some("0")), Err(IngestError::Config(_))));
        assert!(matches!(retention(Some("xx")), Err(IngestError::Config(_))));
    }

    #[test]
    fn no_credentials_in_any_default() {
        let d = Config::default();
        let all = format!("{d:?}");
        assert!(!all.contains("postgres://"), "config must not carry a DSN");
    }
}
