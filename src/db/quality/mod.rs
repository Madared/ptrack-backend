//! `db::quality` — the t8 (FR-28) SQL surface: the `data_quality_check` audit
//! log (write + the NFR-9 24 h reuse read) and the crosscheck's own candidate
//! reads. Tech-lead t8 ruling (option a): these statements live here and
//! nowhere else, because SQL may not leave `db/` (`.pi/STYLE.md`) while
//! `db/read/` is the serving-path read model this tool must not widen (AD-4,
//! NFR-8). Scope is exclusive to t8: the log table plus the A4 §8 candidate
//! reads (roll-call candidates, `party_block_votes` group blocks, `ballots`
//! with `vote_source`/`name_key`); nothing else may be added without a ruling,
//! and no `api/` handler may import this module.
//!
//! A2 split: one file for the log table, one for the candidate reads; the
//! public surface below is the same one `crosscheck` consumed before the split.

pub use candidates::{
    BallotRow, Candidate, GroupBlock, ballots, candidates, group_blocks,
};
pub use log::{CheckLog, LoggedCheck, log_check, recent_check};

mod candidates;
mod log;
