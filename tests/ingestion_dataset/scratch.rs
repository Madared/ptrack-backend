//! Scratch-database helpers for the gated t5 suite (same gate and pattern as
//! `tests/db_live.rs`: `PTRACK_DB_TESTING=1`, dropped and recreated database,
//! migrations applied through the real in-code runner).

use sqlx::{PgPool, Row};

use ptrack_backend::db;

pub const EXPORT: &str =
    "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=IniciativasXVII_json.txt";
pub const PAGE: &str = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx";

/// Connect to a freshly dropped/created scratch DB, or `None` when not gated on.
pub async fn scratch_pool() -> Option<PgPool> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping t5 live-DB suite (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let admin = PgPool::connect("postgres://localhost/postgres").await.expect("admin");
    for sql in [
        "DROP DATABASE IF EXISTS ptrack_t5_test WITH (FORCE)",
        "CREATE DATABASE ptrack_t5_test",
    ] {
        sqlx::query(sql).execute(&admin).await.unwrap();
    }
    admin.close().await;
    let pool = PgPool::connect("postgres://localhost/ptrack_t5_test").await.expect("scratch");
    db::run_migrations(&pool).await.expect("migrations");
    Some(pool)
}

pub async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query(&format!("SELECT count(*)::bigint AS n FROM {table}"))
        .fetch_one(pool)
        .await
        .unwrap()
        .get::<i64, _>("n")
}
