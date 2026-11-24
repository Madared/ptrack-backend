//! Party-level classification of one roll call's `detalhe` (A3/A4 §1-§2):
//! the tally lines and the `ausencias` group list arrive as one HTML
//! string, and the AR prints group blocks and named individuals on the
//! SAME lines, so exactly one pass over the stripped text classifies every
//! item as group, person, or ignored-with-a-reason. The row writers live
//! in [`super::writers`]; the divergence recording in [`super::divergers`]
//! consumes the same [`Classified`] output. Owned by t5.

use crate::domain::norm::norm;

/// One classified `detalhe` item on a `label: items` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Item {
    /// `PSD` or `86-PSD`: a group block, count stated only when printed.
    Group { label: String, acronym: String, count: Option<i32> },
    /// `Maria Silva (PS)`: an explicitly named individual (A4 §1).
    Person { label: String, printed: String, name: String, acronym: String },
}

/// The classification output of one `detalhe`: every item that matched a
/// published shape, plus the two skip classes counted separately (A4 §1).
#[derive(Debug, Default)]
pub(super) struct Classified {
    pub(super) items: Vec<Item>,
    pub(super) unlabelled: Vec<String>,
    pub(super) malformed: Vec<String>,
}

/// Split the tag-stripped `detalhe` into classified items. The two skip
/// classes keep their reason distinct for telemetry (A4 §1): items printed
/// on a line with no `label:` prefix are `no_label_context`, items on a
/// labelled line that match no published shape are `malformed_item`.
pub(super) fn classify(detail: &Option<String>) -> Classified {
    let mut out = Classified::default();
    let Some(raw) = detail else { return out };
    for line in strip_tags(raw).lines() {
        let Some((label, groups)) = line.split_once(':') else {
            if !line.trim().is_empty() {
                out.unlabelled.extend(split_items(line).map(str::to_string));
            }
            continue;
        };
        let (label, groups) = (label.trim(), groups.trim());
        if label.is_empty() || groups.is_empty() {
            continue;
        }
        for printed in split_items(groups) {
            match shape_of(label, printed) {
                Some(item) => out.items.push(item),
                // A bare number is not a group and not a person (A4 §2
                // "count-less but noise-free"): it is dropped silently;
                // anything else is counted as malformed.
                None if !printed.trim().parse::<i32>().is_ok() => {
                    out.malformed.push(printed.to_string());
                }
                None => {}
            }
        }
    }
    out
}

/// The published shape of one comma-separated item.
fn shape_of(label: &str, printed: &str) -> Option<Item> {
    let printed = printed.trim();
    if printed.is_empty() || printed.parse::<i32>().is_ok() {
        return None;
    }
    if printed.ends_with(')') {
        return person_item(label, printed);
    }
    if is_acronym(printed) {
        return Some(Item::Group {
            label: label.to_string(),
            acronym: printed.to_string(),
            count: None,
        });
    }
    // `86-PSD`: the published count glued to the acronym (A4 §2 defect fix).
    let (head, acronym) = printed.split_once('-')?;
    let count = head.parse::<i32>().ok()?;
    if !is_acronym(acronym) {
        return None;
    }
    Some(Item::Group { label: label.to_string(), acronym: acronym.to_string(), count: Some(count) })
}

/// The `Maria Silva (PS)` person shape (A4 §1): name and parenthetical
/// acronym both required; anything else ending in `)` (a one-token name,
/// a non-acronym parenthetical like `(PSD/PS)`) is left to the caller to
/// count as malformed - never guessed into a row.
fn person_item(label: &str, printed: &str) -> Option<Item> {
    let rest = printed.strip_suffix(')')?;
    let (name, acronym) = rest.split_once('(')?;
    let (name, acronym) = (name.trim(), acronym.trim());
    if name.is_empty() || !is_acronym(acronym) || is_acronym(name) {
        return None;
    }
    Some(Item::Person {
        label: label.to_string(),
        printed: printed.to_string(),
        name: name.to_string(),
        acronym: acronym.to_string(),
    })
}

/// Acronyms are short, letter-leading tokens without spaces; two-letter
/// names are never persons. Keeps `CDS-PP`/`IL` groups and `L` out of the
/// person branch.
fn is_acronym(value: &str) -> bool {
    !value.is_empty()
        && value.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && value.split_whitespace().count() == 1
        && value.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.')
}

/// Comma split, whitespace-trimmed, empties dropped.
fn split_items(line: &str) -> impl Iterator<Item = &str> {
    line.split(',').map(str::trim).filter(|v| !v.is_empty())
}

/// Drop the AR's `<I>`/`<BR>` markup, `<BR>` becoming a line break. Nothing
/// else is rewritten: the raw HTML stays in `raw_fetch` only (A3).
pub(super) fn strip_tags(value: &str) -> String {
    let mut out = String::new();
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '<' {
            out.push(c);
            continue;
        }
        let mut tag = String::new();
        for next in chars.by_ref() {
            if next == '>' {
                break;
            }
            tag.push(next);
        }
        if norm(&tag) == "br" {
            out.push('\n');
        }
    }
    out
}
