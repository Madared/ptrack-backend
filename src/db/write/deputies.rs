//! Deputy dataset writers: `deputies` person rows, `mandates` rows and the
//! per-legislature `deputy_parliamentary_names` roster rows (contract §5.3,
//! tech-lead decisions 3 and A6). Owned by t5 (A2 split), names per
//! legislature by t6b.

use crate::db::ingest::DeputiesRows;
use crate::db::write::Tx;
use crate::db::DbError;
use crate::domain::norm::norm;
use crate::domain::DeputyMandate;

/// Upsert a deputy person row; `name_norm` is derived via `domain::norm`.
/// The A4.1 parliamentary name is per roster, written beside it by
/// [`set_deputy_identity`] - this entry point keeps the surface t1 declared
/// unchanged.
pub async fn upsert_deputy<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    id: &str,
    name: &str,
    source_url: Option<&str>,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO deputies (id, name, name_norm, source_url) VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO UPDATE SET name = $2, name_norm = $3, source_url = $4",
    )
    .bind(id)
    .bind(name)
    .bind(norm(name))
    .bind(source_url)
    .execute(tx)
    .await?;
    Ok(())
}

/// Write the A4.1 parliamentary name of one deputy for the roster that
/// states it (migration 0061, A6 ruling 1.1): the key is
/// `(deputy_id, legislature_id)`, so one era's spelling can never overwrite
/// another era's. Same transaction as the person and mandate rows (FR-14).
/// An `ON CONFLICT DO UPDATE` upsert, not an UPDATE: unlike 0052's per-person
/// columns this table has rows only where the roster genuinely states a second
/// spelling AND names the export that stated it. A row whose roster publishes
/// no such name — nor one that merely repeats the official spelling (A6
/// R2.4, enforced here and not only by the parser) — is DELETED, which keeps
/// the A4.1 1(b) equality rule alive as the no-row rule (the second key never
/// duplicates the first) and drops a spelling a new publication removed.
/// Internal matching data, never served (FR-10, AD-3).
pub async fn set_deputy_identity<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    row: &crate::db::ingest::DeputyRow,
) -> Result<(), DbError> {
    let Some((short, source)) = row.short_name.as_deref().zip(row.short_name_source.as_deref()) else {
        return delete_name(tx, row).await;
    };
    if norm(short) == norm(&row.person.name) {
        return delete_name(tx, row).await;
    }
    upsert_name(tx, row, short, source).await
}

/// Remove this roster's name row for one deputy (A6 R2.4: equality means no
/// row, and a publication that stops stating a name must not leave a stale one).
async fn delete_name<'e>(tx: impl sqlx::PgExecutor<'e>, row: &crate::db::ingest::DeputyRow) -> Result<(), DbError> {
    sqlx::query("DELETE FROM deputy_parliamentary_names WHERE deputy_id = $1 AND legislature_id = $2")
        .bind(&row.person.id)
        .bind(&row.legislature_id)
        .execute(tx)
        .await?;
    Ok(())
}

/// Restate the name one roster publishes for one deputy (A6 R2.5: the table
/// mirrors the roster, and a re-run of the same publication changes nothing).
async fn upsert_name<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    row: &crate::db::ingest::DeputyRow,
    short: &str,
    source: &str,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO deputy_parliamentary_names
             (deputy_id, legislature_id, short_name, short_name_norm, short_name_source)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (deputy_id, legislature_id)
         DO UPDATE SET short_name = $3, short_name_norm = $4, short_name_source = $5",
    )
    .bind(&row.person.id)
    .bind(&row.legislature_id)
    .bind(short)
    .bind(norm(short))
    .bind(source)
    .execute(tx)
    .await?;
    Ok(())
}

/// Upsert a mandate row (person × legislature, party at mandate time).
pub async fn upsert_mandate<'e>(
    tx: impl sqlx::PgExecutor<'e>,
    m: &DeputyMandate,
) -> Result<(), DbError> {
    sqlx::query(
        "INSERT INTO mandates (deputy_id, legislature_id, party_id, constituency) VALUES ($1, $2, $3, $4)
         ON CONFLICT (deputy_id, legislature_id) DO UPDATE SET party_id = $3, constituency = $4",
    )
    .bind(&m.deputy_id)
    .bind(&m.legislature_id)
    .bind(m.party.as_ref().map(|p| p.id.clone()))
    .bind(m.constituency.as_deref())
    .execute(tx)
    .await?;
    Ok(())
}

/// Write one deputados replace inside the caller's transaction (FR-14):
/// persons first, then each roster's parliamentary-name row (FK to the person
/// and to the legislature), then mandates (both reference the person row).
pub async fn write_deputies(tx: &mut Tx<'_>, rows: &DeputiesRows) -> Result<(), DbError> {
    for d in &rows.deputies {
        upsert_deputy(&mut **tx, &d.person.id, &d.person.name, d.source_url.as_deref()).await?;
        set_deputy_identity(&mut **tx, d).await?;
    }
    prune_stale_names(&mut **tx, &rows.deputies).await?;
    for m in &rows.mandates {
        let conn = &mut **tx;
        upsert_mandate(conn, m).await?;
    }
    Ok(())
}

/// A6 ruling 2.5: for the legislature being replaced the names table mirrors
/// the roster exactly, so a person the new publication dropped loses the name
/// row it used to state. Scoped to the legislatures this roster speaks for,
/// which is what makes a historical replace unable to touch the current era
/// (and the reverse). Person removal itself is covered by the FK's
/// `ON DELETE CASCADE`.
async fn prune_stale_names(
    conn: &mut sqlx::PgConnection,
    deputies: &[crate::db::ingest::DeputyRow],
) -> Result<(), DbError> {
    let mut keep: std::collections::BTreeMap<&str, Vec<&str>> = std::collections::BTreeMap::new();
    for row in deputies {
        keep.entry(&row.legislature_id).or_default().push(&row.person.id);
    }
    for (legislature_id, ids) in keep {
        sqlx::query(
            "DELETE FROM deputy_parliamentary_names WHERE legislature_id = $1 AND NOT (deputy_id = ANY($2))",
        )
        .bind(legislature_id)
        .bind(&ids)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
