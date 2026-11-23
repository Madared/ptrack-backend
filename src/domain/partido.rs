//! A political party reference row (contract §5.2).

/// Party, keyed by the lowercase acronym (schema rule: `id = lowercase acronym`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Partido {
    /// Lowercase acronym, opaque passthrough id (AD-6).
    pub id: String,
    /// Uppercased acronym as published.
    pub acronym: String,
    /// Full party name.
    pub name: String,
}
