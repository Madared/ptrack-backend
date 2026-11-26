//! Gate, scratch-database lifecycle and seeds for the t8 gated suite. The
//! scratch DB is created/dropped here (never the live `ptrack`): all writes
//! land on `ptrack_t8_test`; the live DB is only ever connected to by the
//! read-only coverage scenario.

use sqlx::{PgPool, Row};

use ptrack_backend::db;

const SCRATCH: &str = "ptrack_t8_test";
const ADMIN_DSN: &str = "postgres://localhost/postgres";

pub struct Session {
    pub pool: PgPool,
    scratch: bool,
}

impl Session {
    /// Fresh empty database + the full embedded migration chain (proves 0100
    /// applies from zero). `None` when the gate is off.
    pub async fn open_fresh() -> Option<Session> {
        if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
            eprintln!("skipping t8 live-DB suite (set PTRACK_DB_TESTING=1)");
            return None;
        }
        let admin = PgPool::connect(ADMIN_DSN).await.expect("admin connect");
        sqlx::query(&format!("DROP DATABASE IF EXISTS {SCRATCH} WITH (FORCE)"))
            .execute(&admin).await.expect("drop old scratch");
        sqlx::query(&format!("CREATE DATABASE {SCRATCH}"))
            .execute(&admin).await.expect("create scratch");
        admin.close().await;
        let pool = PgPool::connect(&format!("postgres://localhost/{SCRATCH}"))
            .await.expect("scratch connect");
        db::run_migrations(&pool).await.expect("migration chain 0001..0100");
        Some(Session { pool, scratch: true })
    }

        /// Read-only connection to the live `ptrack` database, for the candidate
    /// coverage scenario. NO write of any kind may use this session.
    pub async fn open_live_readonly() -> Option<Session> {
        if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
            return None;
        }
        let pool = PgPool::connect("postgres://localhost/ptrack").await.ok()?;
        Some(Session { pool, scratch: false })
    }

    /// Scratch databases are dropped at the end of the suite; the live
    /// connection is only closed.
    pub async fn drop_scratch(self) {
        self.pool.close().await;
        if !self.scratch {
            return;
        }
        let admin = PgPool::connect(ADMIN_DSN).await.expect("admin connect");
        sqlx::query(&format!("DROP DATABASE IF EXISTS {SCRATCH} WITH (FORCE)"))
            .execute(&admin).await.expect("drop scratch");
        admin.close().await;
    }
}

/// Seed one legislature (`l-9`), two roll calls with blocks, two deputies with
/// per-legislature parliamentary names (A6) and diverger ballots, plus a
/// no-block roll call the candidate query must exclude.
pub async fn seed(pool: &PgPool) {
    for sql in [
        "INSERT INTO legislatures VALUES ('l-9', 9, '1985-01-01', '1987-01-01')",
        "INSERT INTO parties VALUES ('ps9', 'PS', 'Partido Socialista')",
        "INSERT INTO deputies (id, name, name_norm) VALUES ('d-ana','Ana Silva','ana silva'), ('d-bob','Bob Costa','bob costa')",
        "INSERT INTO deputy_parliamentary_names VALUES ('d-ana','l-9','A. Silva','a. silva','roster'), ('d-bob','l-9','B. Costa','b. costa','roster')",
        "INSERT INTO initiatives (id, legislature_id, title, title_norm, tipo) VALUES ('i-9','l-9','t','t','PSD')",
        "INSERT INTO roll_calls (id, initiative_id, legislature_id, vote_date, result) VALUES ('r-rich','i-9','l-9','1985-06-01','Aprovado'), ('r-plain','i-9','l-9','1985-06-02','Aprovado'), ('r-empty','i-9','l-9','1985-06-03','Aprovado')",
        "INSERT INTO party_block_votes (roll_call_id, party_acronym, vote, raw_vote, member_count) VALUES ('r-rich','PS','favorable',NULL,40), ('r-rich','PSD','against',NULL,NULL), ('r-plain','PS','favorable',NULL,NULL)",
        "INSERT INTO ballots (roll_call_id, deputy_id, vote, raw_vote, party_acronym, vote_source, name_key) VALUES ('r-rich','d-ana','favorable',NULL,'PS','recorded_divergence','parliamentary_name'), ('r-rich','d-bob','favorable',NULL,'PS','recorded_divergence','full_name')",
    ] {
        sqlx::query(sql).execute(pool).await.expect("seed");
    }
}

pub async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query(&format!("SELECT count(*)::bigint AS n FROM {table}"))
        .fetch_one(pool).await.unwrap().get::<i64, _>("n")
}
