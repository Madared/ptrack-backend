//! Accent/case-insensitive search normalization for `?q=` (FR-29, FR-30).

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// Normalize text for the `*_norm` search columns.
///
/// NFD-decomposes, drops combining marks (diacritics), lowercases, collapses
/// internal whitespace and trims. Deterministic and panic-free on any input,
/// including the empty string. `silva` matches `Silva`; `abstecao` matches
/// `Abstencão`; `12/xvii` matches `12/XVII`.
pub fn norm(input: &str) -> String {
    input
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .flat_map(char::to_lowercase)
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
