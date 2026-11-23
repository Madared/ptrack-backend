//! Shared-kernel domain model: plain Rust, zero I/O (`.pi/STYLE.md`).
//! Owned by t1-schema-domain. No serde/sqlx attributes; row mapping lives in `db/`.

pub mod deputado;
pub mod iniciativa;
pub mod legislatura;
pub mod norm;
pub mod partido;
pub mod vote;

pub use deputado::{Deputado, DeputadoMandate, PartyRef};
pub use iniciativa::{Author, Event, Initiative};
pub use legislatura::Legislatura;
pub use norm::norm;
pub use partido::Partido;
pub use vote::{BallotSource, NameKey, RollCallVote, VoteKind, VoteRecord};
