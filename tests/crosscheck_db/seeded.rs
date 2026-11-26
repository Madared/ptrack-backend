//! AC4 on a real database: flip one recorded state, re-read our side through
//! `db::quality`, and prove the comparer surfaces exactly that ballot as a
//! mismatch — the check genuinely compares stored rows, not fixtures.

use sqlx::PgPool;

use ptrack_backend::crosscheck::compare::compare;
use ptrack_backend::crosscheck::sources::{parse_vote, BUCKETS, Entry, SourceVote};
use ptrack_backend::db::quality;

/// A minimal independent record: PS favorable, both named deputies favorable.
fn source_record() -> SourceVote {
    let favor = BUCKETS[0];
    let value = serde_json::json!({
        "id": "r-rich",
        "resultado": "Aprovado",
        "aFavor": ["PS", "A. Silva (PS)", "B. Costa (PS)"],
    });
    let vote = parse_vote("https://api.openar.pt/v1/votacoes/r-rich", &value)
        .expect("parses").expect("covered");
    assert_eq!(vote.buckets[0].field, favor.0);
    assert!(matches!(&vote.buckets[0].entries[1], Entry::Person { name, .. } if name == "A. Silva"));
    vote
}

pub async fn flipped_ballot_surfaces_as_mismatch(pool: &PgPool) {
    // Baseline: our rows agree with the source record, so the check passes.
    let blocks = quality::group_blocks(pool, "r-rich").await.unwrap();
    let ballots = quality::ballots(pool, "r-rich").await.unwrap();
    let clean = compare(Some("Aprovado"), &blocks, &ballots, &source_record());
    assert_eq!(clean.status, "pass", "seeded rows agree with the source record");

    // Seeded error: Bob's recorded state flips to `other` (verbatim label).
    sqlx::query("UPDATE ballots SET vote = 'other', raw_vote = 'Abstenção' WHERE deputy_id = 'd-bob'")
        .execute(pool).await.unwrap();
    let ballots = quality::ballots(pool, "r-rich").await.unwrap();
    let verdict = compare(Some("Aprovado"), &blocks, &ballots, &source_record());
    assert_eq!(verdict.status, "mismatch");
    let finding = verdict.discrepancies.iter().find(|d| d.kind == "ballot").expect("ballot finding");
    assert_eq!(finding.subject, "B. Costa", "identified by the checked-era printed name");
    assert_eq!(finding.ballot_kind, "recorded_divergence");
    assert_eq!(finding.name_key, "full_name");
    assert!(finding.ours.contains("Abstenção"), "verbatim label reported");
}
