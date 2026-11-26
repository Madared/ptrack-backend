//! Reading one fetched openAR object into [`SourceVote`]: bucket shapes, item
//! classification, and the loud boundary between "the source does not carry
//! this vote" (`Ok(None)` → `not_covered`) and "the source changed shape"
//! (`Err(Parse)` — never a silent pass).

use crate::crosscheck::CheckError;

use super::{Bucket, Entry, SourceVote};

/// `(source field, AR line label, FR-6 state that field claims)`.
///
/// The label is how the source names the bucket upstream (the AR's own
/// printed line), so the comparer can match it against the verbatim text our
/// record stores. The claimed state is what the source *means* by the field —
/// used only to report vocabulary drift, never to re-map stored data
/// (decision 6: `domain::vote::from_raw` is the single mapping table).
pub const BUCKETS: [(&str, &str, &str); 4] = [
    ("aFavor", "A Favor", "favorable"),
    ("contra", "Contra", "against"),
    ("abstencao", "Abstenção", "abstention"),
    ("ausencias", "Ausência", "absent"),
];

/// Turn one fetched object into a `SourceVote`. A `404` body (`{"error":…}`) or
/// an object with no vote id means "this vote is not in the source"; a field
/// that has changed shape is a `Parse` error naming the field, so a source
/// schema change can never read as a pass.
pub fn parse_vote(url: &str, value: &serde_json::Value) -> Result<Option<SourceVote>, CheckError> {
    if value.get("error").is_some() || value.get("id").is_none() {
        return Ok(None);
    }
    let id = match value.get("id") {
        Some(serde_json::Value::String(id)) => id.clone(),
        Some(serde_json::Value::Number(id)) => id.to_string(),
        _ => return Err(CheckError::Parse(format!("{url}: `id` is not a scalar"))),
    };
    Ok(Some(SourceVote { url: url.to_string(), id, outcome: text(value, "resultado"), buckets: buckets(url, value)? }))
}

/// The four stated buckets of one vote, skipping absent/empty ones.
fn buckets(url: &str, value: &serde_json::Value) -> Result<Vec<Bucket>, CheckError> {
    let mut out = Vec::new();
    for (field, label, claimed) in BUCKETS {
        let items = match value.get(field) {
            None | Some(serde_json::Value::Null) => continue,
            Some(serde_json::Value::Array(items)) => items,
            Some(_) => return Err(CheckError::Parse(format!("{url}: `{field}` is no longer a list"))),
        };
        let entries = items.iter().filter_map(classify).collect::<Vec<_>>();
        if !entries.is_empty() {
            out.push(Bucket { field, label, claimed, entries });
        }
    }
    Ok(out)
}

/// One source item → group or person, by the shapes the AR publishes. A
/// parenthetical item without a multi-token name is kept as a group (it is not
/// a person shape), never guessed.
fn classify(item: &serde_json::Value) -> Option<Entry> {
    let printed = item.as_str()?.trim();
    if printed.is_empty() {
        return None;
    }
    if let Some(rest) = printed.strip_suffix(')') {
        let (name, acronym) = rest.split_once('(')?;
        let (name, acronym) = (name.trim(), acronym.trim());
        if !name.is_empty() && !acronym.is_empty() && name.contains(' ') {
            return Some(Entry::Person { name: name.to_string(), acronym: acronym.to_string() });
        }
    }
    match printed.split_once('-') {
        Some((head, tail)) if !tail.is_empty() && head.chars().all(|c| c.is_ascii_digit()) => {
            Some(Entry::Group { acronym: tail.to_string(), count: head.parse::<i32>().ok() })
        }
        _ => Some(Entry::Group { acronym: printed.to_string(), count: None }),
    }
}

/// A scalar field of the fetched object, as a string value.
fn text(value: &serde_json::Value, key: &str) -> Option<String> {
    match value.get(key)? {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.clone()),
        other => Some(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crosscheck::sources::{Entry, BUCKETS};

    fn fixture(path: &str) -> serde_json::Value {
        let raw = std::fs::read_to_string(format!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/crosscheck/fixtures/{}"), path))
            .expect("committed fixture");
        serde_json::from_str(&raw).expect("fixture json")
    }

    fn parsed(path: &str) -> SourceVote {
        parse_vote("https://api.openar.pt/v1/votacoes/x", &fixture(path))
            .expect("parses")
            .expect("covered")
    }

    #[test]
    fn the_xvii_named_fixture_yields_groups_and_individuals_in_order() {
        let vote = parsed("openar_vote_xvii_named.json");
        assert_eq!(vote.id, "139170");
        assert_eq!(vote.outcome.as_deref(), Some("Aprovado"));
        let people = vote.people();
        assert_eq!(people.len(), 12, "every «Name (PS)» item is a person");
        assert_eq!(people[0].2, "aFavor");
        let favor = vote.buckets.iter().find(|b| b.field == "aFavor").expect("aFavor");
        assert!(matches!(&favor.entries[0], Entry::Group { acronym, count: None } if acronym == "PSD"));
        assert!(matches!(&favor.entries[2],
            Entry::Group { acronym, count: Some(12) } if acronym == "PS"), "86-PS shape: count captured");
    }

    #[test]
    fn the_ii_group_fixture_yields_only_blocks_and_no_people() {
        let vote = parsed("openar_vote_ii_group.json");
        assert_eq!(vote.outcome.as_deref(), Some("Rejeitado"));
        assert!(vote.people().is_empty(), "group-level era: no individuals exist to name");
        assert_eq!(vote.groups_of("PCP"), vec!["aFavor"]);
        assert_eq!(vote.groups_of("UDP"), vec!["ausencias"]);
        assert_eq!(vote.buckets.len(), BUCKETS.len());
    }

    #[test]
    fn the_xvi_divergers_fixture_spot_checks_against_a_group_block_of_the_same_party() {
        let vote = parsed("openar_vote_xvi_named.json");
        assert_eq!(vote.outcome.as_deref(), Some("Rejeitado"));
        assert!(vote.groups_of("PS").contains(&"aFavor"), "the block itself");
        assert!(vote.people().iter().any(|(name, _, _)| name == "Luís Dias"));
    }

    #[test]
    fn a_changed_source_shape_is_a_parse_error_naming_the_field_never_a_pass() {
        let mut value = fixture("openar_vote_ii_group.json");
        value["aFavor"] = serde_json::json!({ "renamed": 1 });
        let error = parse_vote("u", &value).unwrap_err();
        assert!(matches!(error, CheckError::Parse(_)));
        assert!(error.to_string().contains("`aFavor`"));
    }

    #[test]
    fn an_error_body_or_missing_id_reads_as_not_covered_not_as_a_crash() {
        let missing = parse_vote("u", &serde_json::json!({ "error": "not found" })).unwrap();
        assert!(missing.is_none());
        assert!(parse_vote("u", &serde_json::json!({ "resultado": "X" })).unwrap().is_none());
        let numeric = parse_vote("u", &serde_json::json!({ "id": 12, "aFavor": ["PSD"] })).unwrap();
        assert_eq!(numeric.expect("id coerced").id, "12");
    }
}
