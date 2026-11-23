//! Read queries — declared by t1, filled by t2/t3/t4. Each stub keeps its
//! SQL and `FromRow` row structs in one file (`.pi/STYLE.md`).

pub mod reference; // t3: legislaturas/partidos reads (§5.1–§5.2)
pub mod deputados; // t3: mandate list/detail reads (§5.3–§5.4)
pub mod iniciativas; // t2: filter_catalogs (used by api::meta); t4 appends its own reads
pub mod votes; // t3: by_deputado (§5.5); t4 appends by_iniciativa
