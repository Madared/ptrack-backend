//! Shared-kernel domain model: plain Rust, zero I/O (`.pi/STYLE.md`).
//! Owned by t1-schema-domain. No serde/sqlx attributes; row mapping lives in `db/`.

pub mod deputy;
pub mod initiative;
pub mod legislature;
pub mod norm;
pub mod party;
pub mod vote;

pub use deputy::{Deputy, DeputyMandate, PartyRef};
pub use initiative::{Author, Event, Initiative};
pub use legislature::Legislature;
pub use norm::norm;
pub use party::Party;
pub use vote::{BallotSource, NameKey, RollCallVote, VoteKind, VoteRecord};
