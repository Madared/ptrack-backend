//! The gazette (`DAR`) vocabulary of the historical exports: the
//! `publicacao[]` reference of a roll call, published under the keys the AR's
//! own JSON export uses so the shared mapping stores it unchanged.
//!
//! This is a *reference*, not a narrative: the AR states the series, the
//! issue number, the date and the official gazette URL, and PTrack keeps
//! them as the join key for any later ballot carrier (tech-lead A3). v0
//! parses no DAR text and derives nothing from it — `pag`, `pubTp`, `pubSL`
//! and `pubLeg` are skipped as bookkeeping (`field_map::SKIP`), because
//! publishing a fragment the contract does not serve would put unobserved
//! structure into the official record.

use super::field_map::{Field, Shape};

/// One `publicacao[]` gazette reference of a roll call.
pub static PUBLICATION: [Field; 4] = [
    Field { element: "pubTipo", wire: "pubTipo", shape: Shape::Leaf },
    Field { element: "pubNr", wire: "pubNr", shape: Shape::NumericId },
    Field { element: "pubdt", wire: "pubdt", shape: Shape::Leaf },
    Field { element: "URLDiario", wire: "URLDiario", shape: Shape::Leaf },
];

#[cfg(test)]
mod tests {
    use crate::ingestion::Source;
    use crate::ingestion::parse_xml::field_map::{FieldMap, Shape, Spec};

    fn map() -> FieldMap {
        FieldMap::for_legislature(Source::Initiatives, 11)
    }

    #[test]
    fn gazette_reference_keys_match_the_json_wire_shape() {
        assert_eq!(map().lookup(Spec::Publication, "pubTipo").map(|f| f.wire), Some("pubTipo"));
        assert_eq!(map().lookup(Spec::Publication, "urldiario").map(|f| f.wire), Some("URLDiario"));
        assert_eq!(map().lookup(Spec::Publication, "pubNr").map(|f| f.shape), Some(Shape::NumericId));
    }

    #[test]
    fn gazette_page_bookkeeping_is_pruned_as_noise() {
        assert!(map().skip("pubSL"));
        assert!(map().skip("pag"));
        assert!(!map().skip("URLDiario"), "the gazette URL itself is published");
    }
}
