//! JSON parsing for the current-legislature AR exports (FR-9). Serde
//! discipline per STYLE rev 3: container-level `rename_all`, an `alias` only
//! for genuine casing exceptions, `default` on every optional, and never
//! `deny_unknown_fields` (upstream adds keys).
//!
//! This file is the module list and re-exports only (tech-lead ruling A2:
//! `mod.rs` ≤ 80 lines). The shared coercion helpers A2 mandates for
//! `parse_json` live in [`coerce`] beside it and are re-exported here, so
//! the public path stays `ingestion::parse_json::…` for `parse.rs`, t6 and
//! the tests; the format-specific DTOs and their mapping live in the three
//! dataset modules.

pub(crate) mod coerce;
pub(crate) mod deputado;
pub(crate) mod iniciativas;
pub(crate) mod vote;

pub use coerce::{Maybe, Scalar, date, flag, note, null_list, number, opaque, text};
pub(crate) use coerce::{body_of, root};
pub use deputado::{deputies, reference};
pub use iniciativas::initiatives;
