//! Orchestration (FR-28): scope, NFR-9 replay, select → fetch → compare →
//! log, one sequential legislature at a time. Every failure path ends in a
//! status on the report, never a panic and never a silent pass (A1).

use sqlx::PgPool;

use crate::db::{self, quality};
use crate::domain::Legislature;
use crate::crosscheck::report::{field, lines, CheckReport};
use crate::crosscheck::sources::{OpenAr, SourceVote};
use crate::crosscheck::{compare, outcome::Outcome, CheckError, Options, REUSE_HOURS, Target};

/// Check every legislature in scope, sequentially, one verdict each. A
/// per-legislature source failure is a status, not an abort: `--all` still
/// covers the rest of the sprint.
pub async fn run(pool: &PgPool, options: &Options) -> Result<Vec<CheckReport>, CheckError> {
    let mut source = OpenAr::new()?;
    let mut reports = Vec::new();
    for legislature in scope(pool, &options.target).await? {
        reports.push(check_one(pool, &mut source, &legislature, options.force).await?);
    }
    Ok(reports)
}

/// The legislatures one run covers (`--legislatura` takes the number or the
/// roman label, because `legislatures.id` is the label and `number` the int).
async fn scope(pool: &PgPool, target: &Target) -> Result<Vec<Legislature>, CheckError> {
    let all = db::read::reference::legislatures(pool).await?;
    let Target::One(value) = target else { return Ok(all) };
    let number = value.parse::<i32>().ok();
    let found = all
        .into_iter()
        .filter(|l| number == Some(l.number) || l.id.eq_ignore_ascii_case(&value))
        .collect::<Vec<_>>();
    if found.is_empty() {
        return Err(CheckError::Config(format!("no ingested legislature matches {value}")));
    }
    Ok(found)
}

/// One legislature: replay a fresh verdict, else select, fetch, compare, log.
async fn check_one(
    pool: &PgPool,
    source: &mut OpenAr,
    legislature: &Legislature,
    force: bool,
) -> Result<CheckReport, CheckError> {
    if let Some(replayed) = replay(pool, &legislature.id, force).await? {
        return Ok(replayed);
    }
    let report = measure(pool, source, &legislature.id).await.into_report();
    write_log(pool, &report).await
}

/// Append the audit row for one verdict (FR-28; never a serving-path write).
async fn write_log(pool: &PgPool, report: &CheckReport) -> Result<CheckReport, CheckError> {
    let detail = report.detail();
    quality::log_check(
        pool,
        &quality::CheckLog {
            legislature_id: &report.legislature_id,
            roll_call_id: &report.roll_call_id,
            our_summary: &report.our_summary,
            source_name: &report.source_name,
            source_url: &report.source_url,
            status: &report.status,
            detail: detail.as_deref(),
        },
    )
    .await?;
    Ok(report.clone())
}

/// The NFR-9 reuse read: a verdict inside the window is replayed from the log
/// with no request to the third party at all.
async fn replay(
    pool: &PgPool,
    legislature_id: &str,
    force: bool,
) -> Result<Option<CheckReport>, CheckError> {
    if force {
        return Ok(None);
    }
    let Some(logged) = quality::recent_check(pool, legislature_id, REUSE_HOURS).await? else {
        return Ok(None);
    };
    let summary = logged.our_summary;
    Ok(Some(CheckReport {
        legislature_id: legislature_id.to_string(),
        roll_call_id: logged.roll_call_id,
        initiative_id: field(&summary, "initiative_id").unwrap_or_default(),
        status: logged.status,
        source_name: logged.source_name,
        source_url: logged.source_url,
        ar_source_url: field(&summary, "ar_source_url").unwrap_or_default(),
        notes: Vec::new(),
        discrepancies: lines(logged.detail),
        our_summary: summary,
        checked_at: logged.checked_at,
        cached: true,
    }))
}

/// Select a candidate, ask the source, compare. Every failure path ends in a
/// status, never a panic and never a silent pass.
async fn measure(pool: &PgPool, source: &mut OpenAr, legislature_id: &str) -> Outcome {
    let candidates = match quality::candidates(pool, legislature_id).await {
        Ok(rows) => rows,
        Err(error) => {
            return Outcome::failed(legislature_id, "no_data", format!("candidate read failed: {error}"))
        }
    };
    let Some(candidate) = candidates.first() else {
        return Outcome::failed(legislature_id, "no_data", "no roll call with a recorded outcome".into());
    };
    match source.vote(&candidate.roll_call_id, &candidate.initiative_id).await {
        Ok(Some(vote)) => measured(pool, legislature_id, candidate, &vote).await,
        Ok(None) => Outcome::failed(
            legislature_id,
            "not_covered",
            format!("the source holds no record of vote {}", candidate.roll_call_id),
        ),
        Err(error) => Outcome::failed(legislature_id, status_for(&error), error.to_string()),
    }
}

/// Error-to-status mapping (the migration's CHECK vocabulary): a changed
/// shape is `parse_error`, anything else means the source could not be
/// measured at all — never a silent pass, never a failure of our data.
fn status_for(error: &CheckError) -> &'static str {
    match error {
        CheckError::Parse(_) => "parse_error",
        _ => "source_unavailable",
    }
}

/// Compare the two records of one vote. A failed read of OUR side ends as
/// `no_data`, the status that says nothing was compared.
async fn measured(
    pool: &PgPool,
    legislature_id: &str,
    candidate: &quality::Candidate,
    vote: &SourceVote,
) -> Outcome {
    let blocks = quality::group_blocks(pool, &candidate.roll_call_id).await;
    let ballots = quality::ballots(pool, &candidate.roll_call_id).await;
    let (Ok(blocks), Ok(ballots)) = (blocks, ballots) else {
        return Outcome::failed(legislature_id, "no_data", "our side could not be read".into());
    };
    let verdict = compare::compare(candidate.result.as_deref(), &blocks, &ballots, vote);
    Outcome::verdict(legislature_id, candidate, vote, verdict, blocks.len(), ballots.len())
}

#[cfg(test)]
mod tests {
    use super::status_for;
    use crate::crosscheck::CheckError;

    #[test]
    fn a_transport_failure_maps_to_source_unavailable_never_a_silent_pass() {
        assert_eq!(status_for(&CheckError::Unreachable("refused".into())), "source_unavailable");
        let db_error = crate::db::DbError::UnknownDataset("down".into());
        assert_eq!(status_for(&CheckError::Db(db_error)), "source_unavailable");
    }

    #[test]
    fn a_changed_source_shape_maps_to_parse_error() {
        assert_eq!(status_for(&CheckError::Parse("`aFavor` is no longer a list".into())), "parse_error");
    }
}
