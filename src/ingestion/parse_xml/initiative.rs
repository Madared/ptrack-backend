//! Field-map rows of the `Iniciativas<Leg>.xml` family (FR-9): the
//! initiative record, its trail phases, the roll calls inside a phase, the
//! author lists and the document links.
//!
//! The wire keys are the AR's own JSON spellings, because the normalized
//! record is mapped by `parse_json`'s DTOs unchanged — that is what keeps
//! one source of truth for the A3/A4 vote-granularity and recorded-divergence
//! rules (tech-lead ruling, t6) instead of a second implementation that can
//! drift away from the official-record guarantees it encodes.

use super::field_map::{Field, Shape, Spec};

/// The record level. `II`, `V`, `IX`, `XI`, `XVI` and `XVII` were measured
/// to spell it identically, so every legislature reads that row set;
/// [`record`] is the entry point where a legislature that renames a field
/// gets its own table.
pub fn record(legislature: i32) -> &'static [Field] {
    // Every legislature measured to date (II, V, IX, XI, XVI, XVII) spells
    // the record identically, so one table serves them all. A legislature
    // that turns out different is added here keyed by its number, and that
    // is the whole per-legislature extension point FR-9 asks for.
    let _ = legislature;
    &RECORD
}

/// One initiative record: identity, type, state, session dates and the
/// nested families the datasets read.
static RECORD: [Field; 17] = [
    Field { element: "IniId", wire: "IniId", shape: Shape::NumericId },
    Field { element: "IniLeg", wire: "IniLeg", shape: Shape::Leaf },
    Field { element: "IniNr", wire: "IniNr", shape: Shape::Leaf },
    Field { element: "IniTitulo", wire: "IniTitulo", shape: Shape::Leaf },
    Field { element: "IniEpigrafe", wire: "IniEpigrafe", shape: Shape::Leaf },
    Field { element: "IniDescTipo", wire: "IniDescTipo", shape: Shape::Leaf },
    Field { element: "IniTipo", wire: "IniTipo", shape: Shape::Leaf },
    Field { element: "IniFase", wire: "IniFase", shape: Shape::Leaf },
    Field { element: "IniSel", wire: "IniSel", shape: Shape::Leaf },
    Field { element: "IniObs", wire: "IniObs", shape: Shape::Leaf },
    Field { element: "DataInicioleg", wire: "DataInicioleg", shape: Shape::Leaf },
    Field { element: "DataFimleg", wire: "DataFimleg", shape: Shape::Leaf },
    Field { element: "IniEventos", wire: "IniEventos", shape: Shape::Items(Spec::Event) },
    Field { element: "IniAutorDeputados", wire: "IniAutorDeputados", shape: Shape::Items(Spec::AuthorDeputy) },
    Field { element: "IniAutorGruposParlamentares", wire: "IniAutorGruposParlamentares", shape: Shape::Items(Spec::AuthorGroup) },
    Field { element: "IniAutorOutros", wire: "IniAutorOutros", shape: Shape::Object(Spec::AuthorOther) },
    Field { element: "Links", wire: "Links", shape: Shape::Items(Spec::Link) },
];

/// One trail phase: name, date, stated note, and the roll calls voted in
/// it (the same position the JSON export publishes them at, so both
/// carriers yield the same rows).
pub static EVENT: [Field; 4] = [
    Field { element: "Fase", wire: "Fase", shape: Shape::Leaf },
    Field { element: "DataFase", wire: "DataFase", shape: Shape::Leaf },
    Field { element: "ObsFase", wire: "ObsFase", shape: Shape::Leaf },
    Field { element: "Votacao", wire: "Votacao", shape: Shape::Items(Spec::RollCall) },
];

/// One roll call: its id and date, its description and outcome, the
/// published meeting columns (A3), the two group-level carriers
/// (`ausencias`, `detalhe`) and the gazette references. `DetalheVotacao` is
/// the only deputy-level carrier the AR has ever used for a nominal list:
/// it is mapped when genuinely present and never synthesized (A3).
pub static ROLL_CALL: [Field; 11] = [
    Field { element: "id", wire: "id", shape: Shape::NumericId },
    Field { element: "data", wire: "data", shape: Shape::Leaf },
    Field { element: "descricao", wire: "descricao", shape: Shape::Leaf },
    Field { element: "detalhe", wire: "detalhe", shape: Shape::Leaf },
    Field { element: "resultado", wire: "resultado", shape: Shape::Leaf },
    Field { element: "reuniao", wire: "reuniao", shape: Shape::Leaf },
    Field { element: "tipoReuniao", wire: "tipoReuniao", shape: Shape::Leaf },
    Field { element: "unanime", wire: "unanime", shape: Shape::Leaf },
    Field { element: "ausencias", wire: "ausencias", shape: Shape::Strings },
    Field { element: "publicacao", wire: "publicacao", shape: Shape::Items(Spec::Publication) },
    Field { element: "DetalheVotacao", wire: "DetalheVotacao", shape: Shape::Items(Spec::Ballot) },
];

/// One stated nominal ballot, mapped through the shared vote pipeline.
/// No historical export measured so far prints it; the gap doc carries the
/// measured count, and the rows stay inert rather than invented (A4.1).
pub static BALLOT: [Field; 4] = [
    Field { element: "CadId", wire: "CadId", shape: Shape::NumericId },
    Field { element: "Nome", wire: "Nome", shape: Shape::Leaf },
    Field { element: "Sigla", wire: "Sigla", shape: Shape::Leaf },
    Field { element: "Voto", wire: "Voto", shape: Shape::Leaf },
];

/// One named author deputy.
pub static AUTHOR_DEPUTY: [Field; 3] = [
    Field { element: "idCadastro", wire: "idCadastro", shape: Shape::NumericId },
    Field { element: "nome", wire: "nome", shape: Shape::Leaf },
    Field { element: "GP", wire: "GP", shape: Shape::Leaf },
];

/// One authoring parliamentary group.
pub static AUTHOR_GROUP: [Field; 1] = [Field { element: "GP", wire: "GP", shape: Shape::Leaf }];

/// The children of the single `IniAutorOutros` authoring entity.
pub static AUTHOR_OTHER: [Field; 2] = [
    Field { element: "nome", wire: "nome", shape: Shape::Leaf },
    Field { element: "sigla", wire: "sigla", shape: Shape::Leaf },
];

/// One published document or page reference of an initiative.
pub static LINK: [Field; 2] = [
    Field { element: "TituloDocumento", wire: "TituloDocumento", shape: Shape::Leaf },
    Field { element: "URL", wire: "URL", shape: Shape::Leaf },
];
