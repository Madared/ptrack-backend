//! Gated live-Postgres suite for t5: the FR-14/FR-8/NFR-9 invariants that no
//! unit test can prove — one transaction per dataset through the REAL write
//! path (`dataset_current::Prepared`), all-or-nothing on an FK failure, the
//! zero-row wipe guard, idempotent re-runs, `party_block_votes` capture with
//! zero invented ballots (A3), the raw-cache audit trail, the NFR-9 interval
//! gate and `--dry-run`. Runs only with `PTRACK_DB_TESTING=1` against a
//! scratch database (same pattern as `tests/db_live.rs`); plain `cargo test`
//! skips it. No network: rows are built in the shapes the parsers produce.

mod rows;
mod scratch;

use ptrack_backend::db;
use ptrack_backend::ingestion::IngestError;
use ptrack_backend::ingestion::Dataset;
use scratch::{EXPORT, count, scratch_pool};

#[tokio::test]
async fn live_dataset_replace_suite() {
    let Some(pool) = scratch_pool().await else { return };

    // 1. reference replace is idempotent and records freshness (FR-14, FR-31)
    let reference = rows::prepared(Dataset::Legislatures, rows::reference());
    reference.guard_wipe(&pool).await.unwrap();
    assert_eq!(reference.replace(&pool, false).await.unwrap().rows, 2);
    reference.replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "legislatura").await, 1, "a re-run changes no rows");
    assert_eq!(count(&pool, "partido").await, 1);
    assert_eq!(count(&pool, "ingestion_freshness").await, 1, "one row per dataset+legislature");
    assert!(db::data_as_of(&pool).await.unwrap().is_some(), "/meta data_as_of advances");

    // 2. deputies: persons, mandates, closure parties (FK order)
    let deputies = rows::prepared(Dataset::Deputies, rows::deputies());
    deputies.replace(&pool, false).await.unwrap();
    deputies.replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "deputado").await, 1);
    assert_eq!(count(&pool, "mandato").await, 1);
    assert_eq!(count(&pool, "partido").await, 1, "the closure adds only what is absent");

    // 3. iniciativas with no ballots: votacao + party blocks, zero voto (A3)
    let no_ballots = rows::prepared(Dataset::Initiatives, rows::initiatives(false));
    no_ballots.replace(&pool, false).await.unwrap();
    no_ballots.replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "iniciativa").await, 1);
    assert_eq!(count(&pool, "iniciativa_event").await, 1, "deterministic event id");
    assert_eq!(count(&pool, "votacao").await, 1, "AC-4: every stated roll call is published");
    assert_eq!(count(&pool, "party_block_votes").await, 2, "party blocks as published");
    assert_eq!(count(&pool, "voto").await, 0, "nothing was invented (A3)");
    let (unanimous, publication): (Option<bool>, Option<String>) = sqlx::query_as(
        "SELECT unanimous, publication FROM votacao WHERE id = '190001'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unanimous, Some(true), "A3 outcome columns are populated");
    assert_eq!(publication.as_deref(), Some("DAR I série n.º 48 de 2026-03-10"));

    // 4. a payload that DOES state a ballot publishes exactly that ballot
    rows::prepared(Dataset::Initiatives, rows::initiatives(true)).replace(&pool, false).await.unwrap();
    assert_eq!(count(&pool, "voto").await, 1);
    assert_eq!(count(&pool, "party_block_votes").await, 2, "no duplicate block rows");
    let mapped: (Option<String>,) =
        sqlx::query_as("SELECT raw_vote FROM voto WHERE deputado_id = 'd-1'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(mapped.0, None, "raw_vote stays NULL for a mapped vote (FR-6)");

    // 5. raw cache: audit row per URL, dedupe on (source_url, sha256) (FR-8)
    let body = "[{\"IniId\":\"900001\"}]";
    assert!(db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), EXPORT, "text/plain", body).await.unwrap().is_some());
    assert!(db::store_raw_fetch(&pool, "iniciativas", Some("XVII"), EXPORT, "text/plain", body).await.unwrap().is_none());
    assert_eq!(count(&pool, "raw_fetch").await, 1);
    let cached = db::raw_cache::latest_raw_for_url(&pool, "iniciativas", EXPORT).await.unwrap().expect("row");
    assert_eq!(cached.source_url, EXPORT, "source_url is auditable by hand (FR-8)");
    let now = chrono::Utc::now();
    let fresh = db::raw_cache::fresh_raw_within(&pool, "iniciativas", Some("XVII"), chrono::Duration::hours(24), now).await.unwrap();
    assert!(fresh.is_some(), "a payload fetched now is reusable (NFR-9)");
    let aged = db::raw_cache::fresh_raw_within(&pool, "iniciativas", Some("XVII"), chrono::Duration::milliseconds(-1), now).await.unwrap();
    assert!(aged.is_none(), "an expired window never reuses");

    // 6. wipe guard: a zero-row parse never replaces live rows (FR-14)
    let empty = rows::prepared(Dataset::Initiatives, rows::initiatives_empty());
    let err = match empty.guard_wipe(&pool).await {
        Err(err) => err,
        Ok(()) => panic!("the wipe guard must refuse"),
    };
    assert!(matches!(err, IngestError::ZeroRows(_)), "{err}");
    assert_eq!(count(&pool, "iniciativa").await, 1, "the served snapshot is untouched");

    // 7. all-or-nothing: one FK failure writes NOTHING from that replace
    let dangling = rows::initiatives_dangling();
    assert!(rows::prepared(Dataset::Initiatives, dangling).replace(&pool, false).await.is_err());
    assert_eq!(count(&pool, "iniciativa").await, 1, "no partial replace");
    assert_eq!(count(&pool, "voto").await, 1, "the failed ballot was rolled back");
    assert_eq!(count(&pool, "votacao").await, 1);

    // 8. NFR-9: the interval gate refuses an immediate second run
    let last = db::freshness::last_success_at(&pool, "iniciativas").await.unwrap();
    assert!(db::freshness::interval_blocks(last, chrono::Utc::now(), chrono::Duration::hours(24)));
    assert!(!db::freshness::interval_blocks(last, chrono::Utc::now(), chrono::Duration::zero()));

    // 9. --dry-run: the same statements, rolled back, counts unchanged
    let before = count(&pool, "iniciativa").await;
    let report = rows::prepared(Dataset::Initiatives, rows::initiatives(true)).replace(&pool, true).await.unwrap();
    assert_eq!(report.rows, 1, "the dry run reports what it would have written");
    assert_eq!(count(&pool, "iniciativa").await, before, "--dry-run writes nothing");

    // 10. retention: the default policy keeps every audit row
    assert_eq!(db::raw_cache::prune_raw_cache(&pool, None).await.unwrap(), 0, "keep-all deletes nothing");
    assert_eq!(count(&pool, "raw_fetch").await, 1);

    // 11. A4: a recorded divergence writes provenance and vote_source; the
    // roll_call ballot of step 4 never carries them (zero-tolerance shape).
    rows::prepared(Dataset::Initiatives, rows::initiatives_diverging())
        .replace(&pool, false)
        .await
        .unwrap();
    let (source, prov): (String, Option<String>) = sqlx::query_as(
        "SELECT vote_source, provenance FROM voto WHERE deputado_id = 'd-1' AND votacao_id = '190001'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(source, "roll_call", "the stated ballot keeps its carrier");
    assert_eq!(prov, None, "roll_call rows carry no provenance (AC5)");
    let (source, prov): (String, Option<String>) = sqlx::query_as(
        "SELECT vote_source, provenance FROM voto WHERE deputado_id = 'd-1' AND votacao_id = '190004'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(source, "recorded_divergence");
    assert!(prov.is_some_and(|p| p.contains("under")), "provenance is mandatory (A4 §4)");

    // 12. A4 §5: row_count_detail is written and idempotent — the JSON
    // object of an identical re-run is equal (AC6/AC9).
    let detail: serde_json::Value = sqlx::query_as::<_, (serde_json::Value,)>(
        "SELECT row_count_detail FROM ingestion_freshness WHERE dataset = 'iniciativas'",
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .0;
    assert_eq!(detail["voto_roll_call"], 1, "one stated full-nominal ballot");
    assert_eq!(detail["voto_recorded_divergence"], 1, "one named diverger");
    assert!(detail["skip_reasons"].is_object());
    rows::prepared(Dataset::Initiatives, rows::initiatives_diverging())
        .replace(&pool, false)
        .await
        .unwrap();
    let again: serde_json::Value = sqlx::query_as::<_, (serde_json::Value,)>(
        "SELECT row_count_detail FROM ingestion_freshness WHERE dataset = 'iniciativas'",
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .0;
    assert_eq!(detail, again, "an identical re-run changes the detail zero (AC6)");
    assert_eq!(count(&pool, "voto").await, 2, "and no ballot row was duplicated (A4 §1)");

    // 13. A4 §1 zero tolerance: party blocks never became ballots — the
    // diverger count stays at the number of printed names.
    assert_eq!(count(&pool, "party_block_votes").await, 2);

    // 14. A4 §3: the index path inserts NO person. Deputies unchanged.
    assert_eq!(count(&pool, "deputado").await, 1, "a detalhe name never creates a deputy");

    // 15. A4.1: the short-name columns hold only genuinely different
    // published spellings, and name_key states the matched key on the
    // diverger row (machine-readable identity audit).
    let (equal_keys, short_rows): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE short_name_norm IS NOT NULL AND short_name_norm = name_norm),
                count(*) FILTER (WHERE short_name_norm IS NOT NULL) FROM deputado",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(equal_keys, 0, "an equal spelling is never stored (A4.1 1b)");
    assert_eq!(short_rows, 1, "the published short name is stored");
    let (key,): (String,) = sqlx::query_as(
        "SELECT name_key FROM voto WHERE votacao_id = '190004' AND deputado_id = 'd-1'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(key, "parliamentary_name", "the row states which key matched");
    let detail2: serde_json::Value = sqlx::query_as::<_, (serde_json::Value,)>(
        "SELECT row_count_detail FROM ingestion_freshness WHERE dataset = 'iniciativas'",
    )
    .fetch_one(&pool)
    .await
    .unwrap()
    .0;
    assert_eq!(detail2["resolved_by"]["parliamentary_name"], 1, "resolved_by telemetry");
    assert_eq!(detail2["resolved_by"]["full_name"], 0, "the other ballot is a roll_call, not a name match");
    assert_eq!(detail2["voto_recorded_divergence"], 1);
}
