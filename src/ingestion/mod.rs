//! `ingestion` bounded context: the only module that talks to the AR open-data
//! portal (FR-7..FR-9, FR-14, FR-31, NFR-9, NFR-12). Never imported by `api/`
//! and never in the request path (AD-4, NFR-10). Owned by t5 (current
//! legislature); t6 adds `parse_xml`/`dataset_backfill` beside it.

pub mod cache;
pub mod config;
pub mod dataset_backfill;
pub mod deputy_index;
pub mod dataset_current;
pub mod discovery;
pub mod fetch;
pub mod parse;
pub mod parse_json;
pub mod parse_xml;

use std::fmt;
use std::time::Duration;

use crate::db::DbError;

/// A served dataset as named in `meta.datasets[]` (contract §5.9). The four
/// datasets of the current-legislature replace (FR-31 phase 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dataset {
    /// `legislatures` rows (reference).
    Legislatures,
    /// `parties` rows (reference).
    Parties,
    /// `deputies` + `mandates` rows.
    Deputies,
    /// `initiatives`, `author`, `initiative_events`, `roll_calls`,
    /// `party_block_votes` (A3/A4 rev-5 spelling) and `ballots` rows.
    Initiatives,
}

/// Every dataset, in dependency order (reference tables first: FKs).
pub const ALL_DATASETS: [Dataset; 4] = [
    Dataset::Legislatures,
    Dataset::Parties,
    Dataset::Deputies,
    Dataset::Initiatives,
];

impl Dataset {
    /// Contract-facing dataset name (Portuguese value, AD-8).
    pub fn as_str(&self) -> &'static str {
        match self {
            Dataset::Legislatures => "legislaturas",
            Dataset::Parties => "partidos",
            Dataset::Deputies => "deputados",
            Dataset::Initiatives => "iniciativas",
        }
    }

    /// Parse a `--dataset` value (one of the four names).
    pub fn from_arg(value: &str) -> Option<Dataset> {
        ALL_DATASETS.into_iter().find(|d| d.as_str() == value)
    }

    /// Portal file families this dataset is derived from (FR-9). Several
    /// served datasets share one family; `cache` fetches every URL once.
    pub fn sources(&self) -> &'static [Source] {
        match self {
            Dataset::Legislatures | Dataset::Parties => &[Source::GroupInfo],
            Dataset::Deputies => &[Source::GroupInfo, Source::BioRegistry],
            Dataset::Initiatives => &[Source::Initiatives],
        }
    }
}

/// An AR portal file family: one `DA*.aspx` listing plus its per-legislature
/// JSON export. `raw_fetch.dataset` is keyed by this, not by the served
/// dataset name, because one InformacaoBase payload feeds three datasets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `DAIniciativas.aspx` → `Iniciativas<Leg>_json.txt`.
    Initiatives,
    /// `DAInformacaoBase.aspx` → `InformacaoBase<Leg>_json.txt` (the AR
    /// family name lives in the literals, not the identifier).
    GroupInfo,
    /// `DARegistoBiografico.aspx` → `RegistoBiografico<Leg>_json.txt`.
    BioRegistry,
}

impl Source {
    /// `raw_fetch.dataset` label for cached payloads of this family.
    pub fn as_str(&self) -> &'static str {
        match self {
            Source::Initiatives => "iniciativas",
            Source::GroupInfo => "base_information",
            Source::BioRegistry => "registo_biografico",
        }
    }

    /// Portal page holding the per-legislature folder listing (FR-7).
    pub fn page(&self) -> &'static str {
        match self {
            Source::Initiatives => "DAIniciativas.aspx",
            Source::GroupInfo => "DAInformacaoBase.aspx",
            Source::BioRegistry => "DARegistoBiografico.aspx",
        }
    }

    /// `fich=` prefix identifying this family's JSON export in a listing.
    pub fn file_prefix(&self) -> &'static str {
        match self {
            Source::Initiatives => "Iniciativas",
            Source::GroupInfo => "InformacaoBase",
            Source::BioRegistry => "RegistoBiografico",
        }
    }
}

/// Which legislature to ingest (`--legislatura current|<number>`). Historical
/// backfill (t6) is only ever reached through `Number`, never by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegislatureSelector {
    /// Highest legislature number the portal lists (FR-31 phase 1 default).
    Current,
    /// One explicit legislature number (17 = XVII).
    Number(i32),
}

impl LegislatureSelector {
    /// Parse `--legislatura`: `current`, a number, or a roman label. t6 uses
    /// the same entry point for one-backfill-per-run selection.
    pub fn number(value: &str) -> Option<LegislatureSelector> {
        if value == "current" {
            return Some(LegislatureSelector::Current);
        }
        crate::ingestion::parse::roman_to_number(value).map(LegislatureSelector::Number)
    }
}

/// Request budget for one URL: listing pages are small, exports are not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Budget {
    /// A `DA*.aspx` listing page.
    Page,
    /// A dataset export body (the live current-legislature payload is ~100 MB).
    Download,
}

/// Minimum spacing between two portal requests (NFR-9).
pub const POLITE_GAP: Duration = Duration::from_millis(1_100);

/// Every failure mode of one ingestion run: one hand-written enum per module
/// (`.pi/STYLE.md`, no `thiserror`).
#[derive(Debug)]
pub enum IngestError {
    /// Environment configuration or CLI arguments are missing or malformed
    /// (NFR-12).
    Config(String),
    /// The portal pages did not yield a usable download URL (FR-7).
    Discovery(String),
    /// Network stage failed after all retries (NFR-9).
    Fetch(String),
    /// Body is not the expected shape, or a record was unreadable (FR-9).
    Parse(String),
    /// The run would replace a non-empty dataset with zero rows (FR-14).
    ZeroRows(String),
    /// Database stage failed; the transaction was rolled back (FR-14).
    Db(DbError),
}

impl fmt::Display for IngestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IngestError::Config(m) => write!(f, "invalid configuration: {m}"),
            IngestError::Discovery(m) => write!(f, "URL discovery failed: {m}"),
            IngestError::Fetch(m) => write!(f, "fetch failed: {m}"),
            IngestError::Parse(m) => write!(f, "parse failed: {m}"),
            IngestError::ZeroRows(m) => write!(f, "refusing to wipe live data: {m}"),
            IngestError::Db(e) => write!(f, "database write failed: {e}"),
        }
    }
}

impl std::error::Error for IngestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            IngestError::Db(e) => Some(e),
            _ => None,
        }
    }
}

impl From<DbError> for IngestError {
    fn from(e: DbError) -> Self {
        IngestError::Db(e)
    }
}

impl From<serde_json::Error> for IngestError {
    fn from(e: serde_json::Error) -> Self {
        IngestError::Parse(e.to_string())
    }
}

