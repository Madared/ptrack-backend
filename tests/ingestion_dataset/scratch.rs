//! Scratch-database helpers for the gated t5 suite (same gate and pattern as
//! `tests/db_live.rs`: `PTRACK_DB_TESTING=1`, dropped and recreated database,
//! migrations applied through the real in-code runner).

use sqlx::{PgPool, Row};

use ptrack_backend::db;

pub const EXPORT: &str =
    "https://app.parlamento.pt/webutils/docs/doc.txt?path=FAKE&fich=IniciativasXVII_json.txt";
pub const PAGE: &str = "https://www.parlamento.pt/Cidadania/Paginas/DAIniciativas.aspx";

/// Connect to a freshly dropped/created scratch DB named by `tag` (one per
/// gated test — the suite binary runs its tests in parallel), or `None`
/// when not gated on.
pub async fn scratch_pool(tag: &str) -> Option<PgPool> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping t5 live-DB suite (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let name = format!("ptrack_t5_{tag}");
    let admin = PgPool::connect("postgres://localhost/postgres").await.expect("admin");
    sqlx::query(&format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)")).execute(&admin).await.unwrap();
    sqlx::query(&format!("CREATE DATABASE {name}")).execute(&admin).await.unwrap();
    admin.close().await;
    let dsn = format!("postgres://localhost/{name}");
    let pool = PgPool::connect(&dsn).await.expect("scratch");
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
