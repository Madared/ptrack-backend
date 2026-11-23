//! Read queries — declared by t1, filled by t2/t3/t4. Each stub keeps its
//! SQL and `FromRow` row structs in one file (`.pi/STYLE.md`).

#[allow(dead_code)] // removed when t3 adds legislaturas/partidos reads
mod reference;
#[allow(dead_code)] // removed when t3 adds deputado list/detail reads
mod deputados;
#[allow(dead_code)] // removed when t4 adds iniciativa list/detail reads
mod iniciativas;
#[allow(dead_code)] // removed when t3 adds per-deputado vote reads
mod votes;
