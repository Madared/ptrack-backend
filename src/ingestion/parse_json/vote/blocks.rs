//! Party-level blocks and deputy ballots of one roll call (A3).
//!
//! The party block is the only group-level fact the AR publishes, so it goes
//! to `votacao_partido` and is NEVER expanded into `voto` rows: that would
//! publish inferred data as an official record (NFR-3), break the verbatim
//! source rule (NFR-11) and make t8's independent cross-check circular.
//! Ballot rows are written only from fields that state one deputy's vote.

use super::RawVotacao;
use crate::db::ingest::{InitiativeRows, PartyVoteRow};
use crate::domain::norm::norm;
use crate::domain::{VoteKind, VoteRecord};
use crate::ingestion::parse_json::{note, opaque, text};

/// The AR's spelling of "this group was not present" in `ausencias`.
const ABSENT_LABEL: &str = "Ausente";

/// Party blocks: the `detalhe` tally lines plus the `ausencias` group list.
pub(super) fn blocks_of(
    votacao_id: &str,
    vote: &RawVotacao,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    for (label, acronym, count) in tally_items(&text(&vote.detail_html)) {
        push_block(votacao_id, &label, acronym, count, rows, warnings);
    }
    for absent in &vote.absences {
        if let Some(acronym) = text(absent) {
            push_block(votacao_id, ABSENT_LABEL, acronym, None, rows, warnings);
        }
    }
}

/// One published block: the FR-6 vocabulary decides the vote, the label is
/// preserved verbatim whenever the single mapping table cannot classify it.
fn push_block(
    votacao_id: &str,
    label: &str,
    acronym: String,
    count: Option<i32>,
    rows: &mut InitiativeRows,
    warnings: &mut Vec<String>,
) {
    let (kind, raw) = VoteKind::from_raw(label);
    if kind == VoteKind::Other {
        note(warnings, &format!("unmapped AR block label: {}", norm(label)));
    }
    rows.party_votes.push(PartyVoteRow {
        votacao_id: votacao_id.to_string(),
        party_key: acronym,
        vote: kind,
        raw_vote: raw,
        member_count: count,
    });
}

/// `(label, acronym, stated count)` per published block line. A count is kept
/// only when the AR states one, never derived from the length of a list.
fn tally_items(detail: &Option<String>) -> Vec<(String, String, Option<i32>)> {
    let Some(raw) = detail else { return Vec::new() };
    let mut items = Vec::new();
    for line in strip_tags(raw).lines() {
        let Some((label, groups)) = line.split_once(':') else { continue };
        let (label, groups) = (label.trim(), groups.trim());
        if label.is_empty() || groups.is_empty() || groups.parse::<i32>().is_ok() {
            continue;
        }
        for group in groups.split(',').map(str::trim).filter(|g| !g.is_empty()) {
            items.push((label.to_string(), group.to_string(), None));
        }
    }
    items
}

/// Drop the AR's `<I>`/`<BR>` markup, `<BR>` becoming a line break. Nothing
/// else is rewritten: the raw HTML stays in `raw_fetch` only (A3).
fn strip_tags(value: &str) -> String {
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

/// Deputy ballots exactly as stated: no completion, no substitution (A3).
/// A ballot naming no cad id is dropped — there is no key to publish it under.
pub(super) fn ballots_of(votacao_id: &str, vote: &RawVotacao, rows: &mut InitiativeRows) {
    for ballot in &vote.ballots {
        let (Some(deputado_id), Some(stated)) = (opaque(&ballot.cad_id), text(&ballot.vote)) else {
            continue;
        };
        let (kind, raw) = VoteKind::from_raw(&stated);
        rows.votos.push(VoteRecord {
            votacao_id: votacao_id.to_string(),
            deputado_id,
            vote: kind,
            raw_vote: raw,
            party_acronym: text(&ballot.acronym),
        });
    }
}

/// Compact gazette reference (`publication`), t6's join key for DAR votes.
pub(super) fn publication_of(items: &[super::RawPublication]) -> Option<String> {
    let rendered: Vec<String> = items
        .iter()
        .filter_map(|p| {
            let series = text(&p.series)?;
            let issue = text(&p.issue).unwrap_or_default();
            let published = text(&p.published).unwrap_or_default();
            Some(format!("{series} n.º {issue} de {published}"))
        })
        .collect();
    (!rendered.is_empty()).then(|| rendered.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(html: &str) -> Vec<(String, String, Option<i32>)> {
        tally_items(&Some(html.to_string()))
    }

    #[test]
    fn tally_lines_become_one_row_per_group() {
        let got = items("A Favor: <I>PS</I>, <I> PSD</I>, <I> IL</I><BR>Contra:<I>PCP</I>, <I> BE</I><BR>Abstenção: <I>CDS-PP</I>");
        assert_eq!(got.len(), 6, "one row per published group");
        assert_eq!(got[0], ("A Favor".to_string(), "PS".to_string(), None));
        assert_eq!(got[2].1, "IL");
        assert_eq!(got[3].0, "Contra");
        assert_eq!(got[4].1, "BE");
        assert_eq!(got[5].0, "Abstenção");
        assert_eq!(got[5].1, "CDS-PP");
    }

    #[test]
    fn block_labels_map_through_the_single_fr_6_table() {
        assert_eq!(VoteKind::from_raw("Contra").0, VoteKind::Against);
        assert_eq!(VoteKind::from_raw("Abstenção").0, VoteKind::Abstention);
        // The block vocabulary is not the ballot vocabulary: an unmapped label
        // stays `other` with the AR value preserved, never reinterpreted.
        let (kind, raw) = VoteKind::from_raw("A Favor");
        assert_eq!(kind, VoteKind::Other);
        assert_eq!(raw.as_deref(), Some("A Favor"));
    }

    #[test]
    fn stated_numbers_are_not_read_as_group_counts() {
        assert!(items("A Favor: 212").is_empty());
    }

    #[test]
    fn malformed_lines_are_skipped_not_guessed() {
        assert!(items("sem dois pontos").is_empty());
        assert!(items("").is_empty());
    }

    #[test]
    fn strip_tags_keeps_values_verbatim() {
        assert_eq!(
            strip_tags("A Favor: <I>PS</I><BR>Contra:<I>BE</I>"),
            "A Favor: PS\nContra:BE"
        );
    }
}
