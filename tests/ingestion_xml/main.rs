//! t6 fixture suite: the historical XML carriers of the AR's exports, read
//! through `parse::parse`, and the equivalence proof the t6 ruling asks for
//! — the same official records, served as JSON and as XML, must produce
//! identical `t1` row structs AND identical warnings, over II and XVII,
//! including a float-id record and a `DD-MM-YYYY` record.
//!
//! Pure: no database, no network (AC-1). Fixtures are trimmed from the live
//! portal (2026-11-24) with every rotation token replaced by `FAKE-TOKEN`.

mod carrier;
mod equivalence;
mod historical_cases;
