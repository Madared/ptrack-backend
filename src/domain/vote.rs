//! FR-6 vote vocabulary and the raw→normalized AR mapping table
//! (tech-lead decision 6: this table lives here and nowhere else).

/// Normalized vote outcome per the API contract §4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteKind {
    /// Voted in favor.
    Favorable,
    /// Voted against.
    Against,
    /// Abstained from voting.
    Abstention,
    /// Recorded as not present.
    Absent,
    /// Unmappable AR value; the original string is kept in `raw_vote`.
    Other,
}

impl VoteKind {
    /// The contract spelling of this variant (§4 vocabulary).
    pub fn as_str(&self) -> &'static str {
        match self {
            VoteKind::Favorable => "favorable",
            VoteKind::Against => "against",
            VoteKind::Abstention => "abstention",
            VoteKind::Absent => "absent",
            VoteKind::Other => "other",
        }
    }

    /// Map an AR raw vote string onto the vocabulary.
    ///
    /// Applies `norm()`, drops non-alphanumeric decoration (AR wraps values
    /// in `«…»`), then matches the binding prefix/contains table. The table
    /// covers both label families the AR publishes: the ballot vocabulary of
    /// a nominal list and the `detalhe` line labels (`A Favor`, `Contra`,
    /// `Abstenção`, `Ausência`) a roll call prints. Anything else — including
    /// the empty string — is `Other` with the original value returned as
    /// `raw_vote`; mapped kinds return `None`.
    pub fn from_raw(ar: &str) -> (VoteKind, Option<String>) {
        let cleaned: String = crate::domain::norm::norm(ar)
            .chars()
            .filter(|c| c.is_alphanumeric() || c.is_whitespace())
            .collect();
        let vote = if cleaned.starts_with("favoravel") || cleaned == "a favor" {
            VoteKind::Favorable
        } else if cleaned.contains("contra") || cleaned.contains("desfavoravel") {
            VoteKind::Against
        } else if cleaned.starts_with("abst") || cleaned.starts_with("isento") {
            VoteKind::Abstention
        } else if cleaned.contains("ausente")
            || cleaned.contains("ausencia")
            || cleaned.contains("faltou")
            || cleaned.contains("falta")
            || cleaned.contains("nao votou")
        {
            VoteKind::Absent
        } else {
            return (VoteKind::Other, Some(ar.to_owned()));
        };
        (vote, None)
    }
}

/// One roll-call event (table `roll_calls`); an initiative may have several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollCallVote {
    /// Opaque AR id (AD-6).
    pub id: String,
    /// Initiative this roll-call votes on.
    pub initiative_id: String,
    /// Legislature the roll-call happened in.
    pub legislature_id: String,
    /// Date of the vote.
    pub vote_date: chrono::NaiveDate,
    /// Optional roll-call title.
    pub title: Option<String>,
    /// Optional AR result string, passed through (values are Portuguese).
    pub result: Option<String>,
    /// Optional source URL for audit (FR-8).
    pub source_url: Option<String>,
}

/// One ballot within a roll call (contract §5.8 row).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoteRecord {
    /// Roll call this ballot belongs to.
    pub roll_call_id: String,
    /// Voting deputy.
    pub deputy_id: String,
    /// Normalized outcome (FR-6).
    pub vote: VoteKind,
    /// Original AR value, present only when `vote` is `Other` (§4).
    pub raw_vote: Option<String>,
    /// Party affiliation at vote time (acronym, may drift from the mandate).
    pub party_acronym: Option<String>,
    /// Which carrier stated this ballot (tech-lead A4, internal column
    /// `vote_source`; the legacy t1 field name is referenced as-is).
    pub vote_source: BallotSource,
    /// Verbatim printed fragment for a recorded divergence (A4, internal);
    /// always `None` for a `roll_call` ballot.
    pub provenance: Option<String>,
    /// Which name key resolved a recorded diverger (tech-lead A4.1, internal
    /// column `name_key`); `full_name` on every other row.
    pub name_key: NameKey,
}

/// How a `ballots` row became an official record (tech-lead A4). Internal
/// (FR-10, AD-3): no `api/` surface selects it; t8 and the gap report read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BallotSource {
    /// A payload published a full named ballot list (`DetalheVotacao`).
    RollCall,
    /// An individual the AR explicitly named in a roll call's `detalhe` as
    /// voting apart from their group. Never derived from a group tally.
    RecordedDivergence,
}

impl BallotSource {
    /// The stored spelling of this source (migration 0051 CHECK vocabulary).
    pub fn as_str(&self) -> &'static str {
        match self {
            BallotSource::RollCall => "roll_call",
            BallotSource::RecordedDivergence => "recorded_divergence",
        }
    }
}

/// Which published name key resolved a deputy-level row (tech-lead A4.1).
/// A parliamentary-name match is a weaker key than a full-name match, so
/// every divergence row states which one hit (internal, FR-10; migration
/// 0052 CHECK vocabulary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum NameKey {
    /// Matched `deputies.name_norm` (the official full name).
    #[default]
    Full,
    /// Matched `deputy_parliamentary_names.short_name_norm` for the checked
    /// legislature (the published parliamentary name, A4.1 ruling 1c: accepted
    /// only with acronym agreement; per-roster storage since A6 ruling 1).
    Parliamentary,
}

impl NameKey {
    /// The stored spelling (migration 0052 CHECK vocabulary).
    pub fn as_str(&self) -> &'static str {
        match self {
            NameKey::Full => "full_name",
            NameKey::Parliamentary => "parliamentary_name",
        }
    }
}
