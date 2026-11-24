//! Shared DB guard for the gated golden tests (tech-lead POLICY R2/R3):
//! the target must be a seed-restored snapshot whose `data_as_of` and
//! per-table counts match `tests/golden/provenance.json`, else the gate
//! self-skips with a printed reason. Scratch-only: until `PTRACK_GOLDEN_DSN`
//! names a target, no database is dialed at all, so a plain run can never
//! migrate or otherwise touch the live `ptrack`.

use ptrack_backend::state::{AppState, SchemaState};
use sqlx::Row;

/// Endpoint-relevant tables whose row counts pin the captured baseline (R2).
pub(crate) const TABLES: [&str; 10] = [
    "author",
    "ballots",
    "deputies",
    "ingestion_freshness",
    "initiative_events",
    "initiatives",
    "legislatures",
    "mandates",
    "parties",
    "roll_calls",
];

/// One-line seed restore command quoted in every skip reason (POLICY).
const RESTORE: &str = "createdb ptrack_golden && zcat tests/golden/seed/golden_seed.sql.gz | psql -q ptrack_golden && export PTRACK_GOLDEN_DSN=postgres://localhost/ptrack_golden";

/// provenance() loads the committed capture manifest behind every gate.
pub(crate) fn provenance() -> serde_json::Value {
    let path = format!("{}/tests/golden/provenance.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    serde_json::from_str(&text).expect("provenance.json is JSON")
}

/// golden_state() yields ready state on the guarded snapshot, or `None`
/// after printing the POLICY R3 skip reason. It dials no database before
/// `PTRACK_GOLDEN_DSN` is set and never migrates: the seed is already fully
/// migrated, and the golden path is read-only against every DB, live or not.
pub(crate) async fn golden_state() -> Option<AppState> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("golden gate SKIPPED: set PTRACK_DB_TESTING=1 to run the golden suites");
        return None;
    }
    let dsn = match std::env::var("PTRACK_GOLDEN_DSN") {
        Ok(dsn) => dsn,
        Err(_) => {
            eprintln!(
                "golden gate SKIPPED: PTRACK_GOLDEN_DSN is unset; the gates are scratch-only and \
                 never touch a live DB. Restore the seed first: {RESTORE}"
            );
            return None;
        }
    };
    let pool = sqlx::PgPool::connect(&dsn).await.expect("golden DB");
    if let Err(reason) = state_matches_manifest(&pool).await {
        eprintln!("golden gate SKIPPED: {reason}. Restore it: {RESTORE}");
        return None;
    }
    let schema = SchemaState::new();
    schema.set_ready();
    Some(AppState { pool, schema })
}

/// state_matches_manifest() compares the target DB's `data_as_of` and
/// per-table row counts against `provenance.json` (POLICY R3 step 2).
/// `Err` carries the mismatch reason; only a state-matched DB may hard-fail
/// later — a mismatch failure is a harness defect, not a finding.
async fn state_matches_manifest(pool: &sqlx::PgPool) -> Result<(), String> {
    let manifest = provenance();
    let expected = manifest["data_as_of"].as_str().expect("manifest data_as_of");
    let actual = match ptrack_backend::db::data_as_of(pool).await {
        Ok(Some(ts)) => ptrack_backend::api::envelope::format_utc(&ts),
        Ok(None) => "no ingestion_freshness row".to_string(),
        Err(e) => return Err(format!("cannot read data_as_of: {e}")),
    };
    if actual != expected {
        return Err(format!("target DB data_as_of {actual:?} != manifest {expected:?}"));
    }
    for table in TABLES {
        let want = manifest["counts"][table]
            .as_i64()
            .unwrap_or_else(|| panic!("provenance counts lack {table}"));
        let got = row_count(pool, table).await?;
        if got != want {
            return Err(format!("target DB {table} has {got} rows, manifest says {want}"));
        }
    }
    Ok(())
}

/// row_count() reads one baseline table's row count from the target DB.
async fn row_count(pool: &sqlx::PgPool, table: &str) -> Result<i64, String> {
    sqlx::query(&format!("SELECT count(*)::bigint AS n FROM {table}"))
        .fetch_one(pool)
        .await
        .map(|row| row.get::<i64, _>("n"))
        .map_err(|e| e.to_string())
}
