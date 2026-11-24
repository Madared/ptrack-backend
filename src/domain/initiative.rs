//! Legislative initiatives: the list/detail row, authors and trail events
//! (contract §5.6/§5.7).

use chrono::NaiveDate;

/// An author of an initiative, in published order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Author {
    /// Name as published.
    pub name: String,
    /// Party acronym at publication time, when published.
    pub party_acronym: Option<String>,
}

/// One trail event of an initiative (`initiative_events`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Event date; `None` when the AR publishes none.
    pub date: Option<NaiveDate>,
    /// Event kind, opaque AR value (Portuguese, passed through, AD-6).
    pub kind: String,
    /// Free-text description as published.
    pub description: Option<String>,
    /// Position within the initiative's event trail (ordering key).
    pub ordinal: i32,
}

/// A legislative initiative as served from `initiatives` + children.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Initiative {
    /// Opaque AR id (AD-6).
    pub id: String,
    /// Legislature it was tabled in.
    pub legislature_id: String,
    /// Title as published (values stay in Portuguese, NFR-11).
    pub title: String,
    /// Official number, e.g. `12/XVII`, when published.
    pub number: Option<String>,
    /// Initiative type, opaque AR value.
    pub tipo: String,
    /// Current state, opaque AR value, when published.
    pub estado: Option<String>,
    /// Date of the most recent trail event.
    pub last_event_date: Option<NaiveDate>,
    /// Source URL for audit (FR-8).
    pub source_url: Option<String>,
    /// Authors in published order.
    pub authors: Vec<Author>,
    /// Trail events in order.
    pub events: Vec<Event>,
}
