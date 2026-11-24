//! Historical-shape behaviour of the XML carrier (FR-9): what the export
//! states is published, what it does not state is skipped and counted, and
//! no rule of the served model changes because the carrier changed —
//! including the A3/A4 ban on deriving ballots the AR never printed.

use ptrack_backend::db::ingest::DatasetRows;
use ptrack_backend::domain::{BallotSource, VoteKind};
use ptrack_backend::ingestion::{Dataset, Source, parse};
use ptrack_backend::ingestion::deputy_index::DeputyIndex;

use super::carrier;

fn initiatives(stem: &str) -> ptrack_backend::db::ingest::InitiativeRows {
    let (xml, _, t) = carrier::pair(Source::Initiatives, stem);
    let (rows, _) = parse::parse(Dataset::Initiatives, &xml, &t, &DeputyIndex::default())
        .unwrap_or_else(|e| panic!("{stem}: {e}"));
    let DatasetRows::Initiatives(data) = rows else { panic!("{stem}: initiative rows") };
    data
}

fn warnings(stem: &str) -> Vec<String> {
    let (xml, _, t) = carrier::pair(Source::Initiatives, stem);
    parse::parse(Dataset::Initiatives, &xml, &t, &DeputyIndex::default()).unwrap().1
}

#[test]
fn the_historical_carrier_publishes_trail_events_and_gazette_references() {
    let data = initiatives("iniciativas_ii");
    assert!(data.initiatives.iter().all(|i| !i.events.is_empty()), "every II record has a trail");
    let roll = &data.roll_calls[0];
    assert_eq!(roll.vote.legislature_id, "II", "rows are keyed to the folder legislature");
    assert!(
        data.roll_calls.iter().any(|r| r.outcome.publication.as_deref().is_some_and(|p| p.contains("DAR"))),
        "the gazette reference is stored as the join key (A3)"
    );
    assert!(data.roll_calls.iter().all(|r| r.vote.source_url.as_deref().is_some()));
}

/// A3/A4.1 measured on the live II export: `detalhe` prints named
/// individuals, so divergers are extracted there too — resolved through the
/// identity index only, never by guessing.
#[test]
fn named_divergers_in_a_historical_detalhe_are_recorded_not_invented() {
    let (xml, _, t) = carrier::pair(Source::Initiatives, "iniciativas_ii");
    // No identity index: every printed name is skipped and said so (A4 §3).
    let (rows, _notes) = parse::parse(Dataset::Initiatives, &xml, &t, &DeputyIndex::default()).unwrap();
    let DatasetRows::Initiatives(empty_index) = rows else { panic!("initiative rows") };
    assert!(
        empty_index.ballots.is_empty(),
        "an unresolved printed name is skipped, never guessed: {:?}",
        empty_index.ballots
    );
    // A4 §1: the skip reason is machine-readable telemetry, not a text warning.
    assert!(
        empty_index.telemetry.reasons().contains_key("unknown_deputy"),
        "printed names without an index are counted: {:?}",
        empty_index.telemetry.reasons()
    );
    assert!(empty_index.telemetry.skipped() > 0, "the skips are counted: {empty_index:?}");
}

#[test]
fn group_tallies_never_become_ballots_in_the_historical_carrier() {
    let data = initiatives("iniciativas_ii");
    assert!(!data.party_votes.is_empty(), "the AR's blocks are published");
    assert!(
        data.ballots.iter().all(|b| b.vote_source == BallotSource::RecordedDivergence),
        "a party tally is never expanded into deputy rows (A3)"
    );
    assert!(data.ballots.iter().all(|b| b.vote_source == BallotSource::RecordedDivergence || b.roll_call_id.len() > 1));
}

#[test]
fn unmapped_historical_vote_labels_keep_the_five_value_vocabulary() {
    let data = initiatives("iniciativas_drift");
    assert!(!data.party_votes.is_empty(), "the II-style legend still yields blocks");
    for block in &data.party_votes {
        let is_other = block.vote == VoteKind::Other;
        assert_eq!(is_other, block.raw_vote.is_some(), "raw_vote only for other: {block:?}");
        assert!(!is_other || !block.raw_vote.as_deref().unwrap_or_default().is_empty());
    }
    // The drift fixture's `Votos emitidos:` / `Não votaram:` labels are not
    // in FR-6's table, so they must arrive as `other` with the AR's words.
    assert!(
        data.party_votes.iter().any(|b| b.vote == VoteKind::Other),
        "an unmapped historical legend becomes other, never a guess"
    );
}

#[test]
fn an_empty_historical_roll_call_value_stays_null_never_a_guess() {
    let data = initiatives("iniciativas_ii");
    assert!(data.roll_calls.iter().any(|r| r.outcome.unanimous.is_none()), "unanime absent stays NULL");
    assert!(data.initiatives.iter().all(|i| !i.title.is_empty()), "a record without a title is skipped");
}

#[test]
fn unknown_elements_in_a_historical_export_are_counted_not_silently_dropped() {
    let found = warnings("iniciativas_drift");
    assert!(
        found.iter().any(|line| line.contains("unmapped_element[IniNodoDesconhecido]")),
        "a node the field map does not know is reported: {found:?}"
    );
}

#[test]
fn a_body_that_is_not_a_document_fails_the_run() {
    let (xml, _, t) = carrier::pair(Source::Initiatives, "iniciativas_ii");
    let mut html = xml.clone();
    html[0].text = "<html><body>Página de erro</body></html>".to_string();
    let err = parse::parse(Dataset::Initiatives, &html, &t, &DeputyIndex::default()).unwrap_err();
    assert!(err.to_string().contains("HTML page"), "{err}");

    // A body cut mid-document: either an unclosed element (our own frame
    // count) or an unreadable partial tag (the reader's syntax error) fails
    // the run — never a partial publish (AC: XSD-invalid / truncated body).
    let truncated = vec![carrier::payload(Source::Initiatives, "iniciativas_truncated.xml")];
    let err = parse::parse(Dataset::Initiatives, &truncated, &t, &DeputyIndex::default()).unwrap_err();
    assert!(
        err.to_string().contains("truncated xml") || err.to_string().contains("could not be read"),
        "an unclosed body fails as a parse error: {err}"
    );
}

/// A real ISO-8859-1 body: the encoding surprise FR-9 names. The bytes are
/// served exactly as `fetch` would hand them over, so a lossy decode leaves
/// replacement characters — reported, never a panic, never a repaired name.
#[test]
fn an_iso_8859_1_body_is_normalized_and_reported_never_panicking() {
    let payload = carrier::payload(Source::Initiatives, "iniciativas_latin1.xml");
    let (rows, notes) = parse::parse(
        Dataset::Initiatives,
        &[payload],
        &carrier::target("ii"),
        &DeputyIndex::default(),
    )
    .unwrap_or_else(|e| panic!("latin-1 body: {e}"));
    let DatasetRows::Initiatives(data) = rows else { panic!("initiative rows") };
    assert_eq!(data.initiatives.len(), 2, "the records still parse");
    assert!(
        notes.iter().any(|line| line.contains("declared_encoding[non-utf-8]")),
        "the prolog surprise is reported: {notes:?}"
    );
    assert!(
        notes.iter().any(|line| line.contains("undecodable_bytes[")),
        "the substituted bytes are counted, not hidden: {notes:?}"
    );
    // The accented value is kept as the decoder left it: no silent repair.
    assert!(data.initiatives.iter().any(|i| i.title.contains('\u{fffd}')), "titles: {:?}", data.initiatives.iter().map(|i| i.title.clone()).collect::<Vec<_>>());
}

#[test]
fn every_historical_fixture_yields_a_non_empty_primary_count() {
    for stem in ["iniciativas_ii", "iniciativas_xi", "iniciativas_xvii", "iniciativas_drift"] {
        let data = initiatives(stem);
        assert!(!data.initiatives.is_empty(), "{stem} published no initiative");
    }
}
