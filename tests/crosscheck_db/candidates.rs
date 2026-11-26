//! Candidate-read invariants (FR-28 coverage + determinism): only comparable
//! roll calls appear, re-runs pick the same vote, and `ballots` joins the
//! checked-era parliamentary name (A6).

use sqlx::PgPool;

use ptrack_backend::db::quality;

pub async fn only_comparable_roll_calls(pool: &PgPool) {
    let rows = quality::candidates(pool, "l-9").await.unwrap();
    let ids: Vec<&str> = rows.iter().map(|c| c.roll_call_id.as_str()).collect();
    assert_eq!(ids, vec!["r-rich", "r-plain"], "roll call without blocks is never a candidate");
    assert_eq!(rows[0].ballots, 2);
    assert_eq!(rows[0].buckets, 2, "favorable + against");
    assert_eq!(rows[0].result.as_deref(), Some("Aprovado"));
}

pub async fn order_is_deterministic_across_reruns(pool: &PgPool) {
    let first = quality::candidates(pool, "l-9").await.unwrap();
    let again = quality::candidates(pool, "l-9").await.unwrap();
    assert_eq!(first, again, "re-runs check the same vote in the same order");
}

pub async fn ballots_carry_the_checked_era_names_a6(pool: &PgPool) {
    let rows = quality::ballots(pool, "r-rich").await.unwrap();
    assert_eq!(rows.len(), 2);
    let ana = rows.iter().find(|b| b.deputy_id == "d-ana").expect("ana");
    assert_eq!(ana.short_name.as_deref(), Some("A. Silva"), "the l-9 roster spelling");
    assert_eq!(ana.ballot_kind, "recorded_divergence");
    assert_eq!(ana.name_key, "parliamentary_name");
    let blocks = quality::group_blocks(pool, "r-rich").await.unwrap();
    assert_eq!(blocks.len(), 2, "both published blocks, ordered by acronym");
    assert_eq!(blocks[0].party_acronym, "PS");
    assert_eq!(blocks[0].member_count, Some(40), "published counts survive the read");
}

/// On the live (read-only) database: every legislature the API serves yields
/// at least one candidate — AC3's precondition, `no_data` signals a t5/t6 gap.
pub async fn template_covers_every_served_legislature(pool: &PgPool) {
    let legislatures = ptrack_backend::db::read::reference::legislatures(pool).await.unwrap();
    assert!(!legislatures.is_empty(), "live ptrack serves legislatures");
    for legislature in &legislatures {
        let rows = quality::candidates(pool, &legislature.id).await.unwrap();
        assert!(!rows.is_empty(), "{}: no crosscheck candidate (t5/t6 defect signal)", legislature.id);
        let first = &rows[0];
        let blocks = quality::group_blocks(pool, &first.roll_call_id).await.unwrap();
        assert!(!blocks.is_empty(), "{}: candidate without blocks", legislature.id);
    }
}
