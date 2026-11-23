//! A legislature of the Assembleia da República (unicameral, NFR-7).

use chrono::NaiveDate;

/// One legislature (e.g. XVII), identified by its opaque AR id (AD-6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Legislatura {
    /// Opaque AR id.
    pub id: String,
    /// Roman-number value as an integer per contract §5.1.
    pub number: i32,
    /// Session start date.
    pub start_date: NaiveDate,
    /// Session end date; `None` while the legislature is open.
    pub end_date: Option<NaiveDate>,
}
