//! Gated live-Postgres suite for t1 (migrate runner, FR-14 upsert idempotency,
//! FR-6 CHECK failure paths, FK rejection, freshness, raw cache). Runs only
//! with `PTRACK_DB_TESTING=1` against a scratch database; plain `cargo test`
//! skips it, keeping the suite green without a live DB (sprint shared rule).

use sqlx::{PgPool, Row};

use ptrack_backend::db::{self, write};
use ptrack_backend::domain::{DeputyMandate, Event, Legislature, PartyRef, VoteKind, VoteRecord};

/// Connect to a freshly dropped/created scratch DB, or `None` when not gated on.
async fn scratch_pool() -> Option<PgPool> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping live-DB suite (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let admin = PgPool::connect("postgres://localhost/postgres").await.expect("admin");
    sqlx::query("DROP DATABASE IF EXISTS ptrack_t1_test WITH (FORCE)")
        .execute(&admin).await.unwrap();
    sqlx::query("CREATE DATABASE ptrack_t1_test")
        .execute(&admin).await.unwrap();
    admin.close().await;
    Some(PgPool::connect("postgres://localhost/ptrack_t1_test").await.expect("scratch"))
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query(&format!("SELECT count(*)::bigint AS n FROM {table}"))
        .fetch_one(pool).await.unwrap()
        .get::<i64, _>("n")
}

/// Seed the rows every scenario shares (ids chosen once, vocabulary seeds first).
async fn seed(pool: &PgPool) {
    for sql in [
        "INSERT INTO legislatures VALUES ('l-1', 17, '2026-01-01', NULL)",
        "INSERT INTO parties VALUES ('ps', 'PS', 'Partido Socialista')",
        "INSERT INTO deputies (id, name, name_norm) VALUES ('d-x','X','x'), ('d-1','Ana','ana')",
        "INSERT INTO initiatives (id, legislature_id, title, title_norm, tipo) VALUES ('i-1','l-1','t','t','PSD')",
        "INSERT INTO roll_calls (id, initiative_id, legislature_id, vote_date) VALUES ('v-1','i-1','l-1','2026-03-10'), ('v-2','i-1','l-1','2026-03-11')",
    ] {
        sqlx::query(sql).execute(pool).await.unwrap();
    }
}

async fn migrations_are_applied_once(pool: &PgPool) {
    db::run_migrations(pool).await.unwrap();
    let after_first = count(pool, "_sqlx_migrations").await;
    db::run_migrations(pool).await.unwrap(); // re-run: no-op
    assert_eq!(count(pool, "_sqlx_migrations").await, after_first, "re-running applies nothing new");
    assert!(after_first >= 2, "t1's 0001+0002 are present (later items append more: t5 adds 0050)");
}

async fn empty_freshness_is_none(pool: &PgPool) {
    assert_eq!(db::data_as_of(pool).await.unwrap(), None, "empty DB reports no as-of");
    assert!(db::dataset_freshness(pool).await.unwrap().is_empty());
}

async fn vocabulary_checks_reject_bad_rows(pool: &PgPool) {
    let bad_vocab = sqlx::query("INSERT INTO ballots (roll_call_id, deputy_id, vote) VALUES ('v-1','d-x','here')")
        .execute(pool).await;
    assert!(bad_vocab.is_err(), "unknown vocabulary must be rejected (FR-6)");

    let raw_on_mapped = sqlx::query("INSERT INTO ballots (roll_call_id, deputy_id, vote, raw_vote) VALUES ('v-1','d-x','favorable','A favor')")
        .execute(pool).await;
    assert!(raw_on_mapped.is_err(), "raw_vote on mapped vote breaks the CHECK (FR-6)");

    let other_without_raw = sqlx::query("INSERT INTO ballots (roll_call_id, deputy_id, vote) VALUES ('v-2','d-x','other')")
        .execute(pool).await;
    assert!(other_without_raw.is_err(), "other without raw_vote breaks the CHECK (FR-6)");

    sqlx::query("INSERT INTO ballots (roll_call_id, deputy_id, vote, raw_vote) VALUES ('v-2','d-x','other','n/i')")
        .execute(pool).await.unwrap();
    assert_eq!(count(pool, "ballots").await, 1);
}

async fn fk_violation_surfaces_as_dberror(pool: &PgPool) {
    let m = DeputyMandate {
        deputy_id: "d-1".into(), name: "Ana".into(),
        party: Some(PartyRef { id: "nope".into(), acronym: "N".into() }),
        constituency: None, legislature_id: "l-1".into(),
    };
    let err = write::upsert_mandate(&*pool, &m).await.unwrap_err();
    assert!(matches!(err, db::DbError::Sqlx(sqlx::Error::Database(_))), "FK reject => DbError: {err}");
}

async fn upserts_are_idempotent(pool: &PgPool) {
    let l = Legislature { id: "l-1".into(), number: 17, start_date: "2026-01-01".parse().unwrap(), end_date: None };
    write::upsert_legislature(&*pool, &l).await.unwrap(); // same values, again
    assert_eq!(count(pool, "legislatures").await, 1);

    let e = Event { date: None, kind: "Admitido".into(), description: Some("Mesa".into()), ordinal: 1 };
    assert_eq!(write::initiative_event_id("i-1", &e), write::initiative_event_id("i-1", &e), "hash id deterministic");
    write::upsert_event(&*pool, "i-1", &e).await.unwrap();
    write::upsert_event(&*pool, "i-1", &e).await.unwrap();
    assert_eq!(count(pool, "initiative_events").await, 1);

    let v = VoteRecord { roll_call_id: "v-1".into(), deputy_id: "d-1".into(),
        vote: VoteKind::Favorable, raw_vote: None, party_acronym: Some("PS".into()), vote_source: ptrack_backend::domain::BallotSource::RollCall, provenance: None, name_key: ptrack_backend::domain::NameKey::Full };
    write::upsert_ballot(&*pool, &v).await.unwrap();
    write::upsert_ballot(&*pool, &v).await.unwrap();
    assert_eq!(count(pool, "ballots").await, 2, "re-inserted identical ballot adds nothing");
}

async fn freshness_and_raw_cache(pool: &PgPool) {
    let src = "https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx";
    db::upsert_freshness(pool, "deputados", "l-1", src, 230, &serde_json::json!({"deputado": 230})).await.unwrap();
    db::upsert_freshness(pool, "deputados", "l-1", src, 231, &serde_json::json!({"deputado": 231})).await.unwrap(); // advances, never duplicates
    assert_eq!(count(pool, "ingestion_freshness").await, 1);
    assert!(db::data_as_of(pool).await.unwrap().is_some());
    let rows = db::dataset_freshness(pool).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].dataset, "deputados");
    assert_eq!(rows[0].source_url, src);

    let url = "https://www.parlamento.pt/x.json";
    assert!(db::store_raw_fetch(pool, "deputados", Some("l-1"), url, "text/plain", "[{}]").await.unwrap().is_some());
    assert!(db::store_raw_fetch(pool, "deputados", Some("l-1"), url, "text/plain", "[{}]").await.unwrap().is_none(), "same content+url dedupes");
    let got = db::latest_raw_for(pool, "deputados", Some("l-1")).await.unwrap().expect("cached row");
    assert_eq!(got.payload, "[{}]");
    assert_eq!(count(pool, "raw_fetch").await, 1);
}

#[tokio::test]
async fn live_db_suite() {
    let Some(pool) = scratch_pool().await else { return };
    migrations_are_applied_once(&pool).await;
    empty_freshness_is_none(&pool).await;
    seed(&pool).await;
    vocabulary_checks_reject_bad_rows(&pool).await;
    fk_violation_surfaces_as_dberror(&pool).await;
    upserts_are_idempotent(&pool).await;
    freshness_and_raw_cache(&pool).await;
}
