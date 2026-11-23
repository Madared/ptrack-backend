//! Deputies: the person row and the person×legislatura mandate view (§5.3).

/// A deputy as a person: one row per AR cad id (AD-6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deputado {
    /// Opaque AR cad id.
    pub id: String,
    /// Name as published (Portuguese values, never translated, NFR-11).
    pub name: String,
}

/// Minimal party reference embedded in a mandate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRef {
    /// Lowercase acronym id.
    pub id: String,
    /// Uppercased acronym.
    pub acronym: String,
}

/// One mandate: a person within a legislature, optionally on a party's list
/// (tech-lead decision 3 — this is what `/deputados` lists).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeputadoMandate {
    /// Person id.
    pub deputado_id: String,
    /// Person name (denormalized for the list row).
    pub name: String,
    /// Party for this mandate; `None` when published without one.
    pub party: Option<PartyRef>,
    /// Electoral constituency, opaque AR value.
    pub constituency: Option<String>,
    /// Legislature this mandate belongs to.
    pub legislatura_id: String,
}
