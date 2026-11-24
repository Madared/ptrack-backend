//! Field-map rows of the roster families: `InformacaoBase<Leg>.xml`
//! (legislature, groups, deputies) and `RegistoBiografico<Leg>.xml` (the
//! seat record). Same rule as the initiative family: the wire keys are the
//! AR's own JSON spellings, because the normalized record is mapped by
//! `parse_json`'s DTOs (tech-lead ruling, t6).

use super::field_map::{Field, Shape, Spec};

/// The `Legislatura` document root.
pub static BASE_INFORMATION: [Field; 3] = [
    Field { element: "DetalheLegislatura", wire: "DetalheLegislatura", shape: Shape::Object(Spec::LegislatureDetail) },
    Field { element: "GruposParlamentares", wire: "GruposParlamentares", shape: Shape::Items(Spec::Group) },
    Field { element: "Deputados", wire: "Deputados", shape: Shape::Items(Spec::Deputy) },
];

/// `DetalheLegislatura`: the AR's own session record of one legislature.
pub static LEGISLATURE_DETAIL: [Field; 4] = [
    Field { element: "id", wire: "id", shape: Shape::NumericId },
    Field { element: "sigla", wire: "sigla", shape: Shape::Leaf },
    Field { element: "dtini", wire: "dtini", shape: Shape::Leaf },
    Field { element: "dtfim", wire: "dtfim", shape: Shape::Leaf },
];

/// One `pt_gov_ar_objectos_GPOut` parliamentary group.
pub static GROUP: [Field; 2] = [
    Field { element: "nome", wire: "nome", shape: Shape::Leaf },
    Field { element: "sigla", wire: "sigla", shape: Shape::Leaf },
];

/// One deputy record (`DadosDeputadoOrgaoPlenario`): cad id, both published
/// name spellings, circle, group affiliations and seat situations.
pub static DEPUTY: [Field; 8] = [
    Field { element: "DepCadId", wire: "DepCadId", shape: Shape::NumericId },
    Field { element: "DepId", wire: "DepId", shape: Shape::NumericId },
    Field { element: "DepNomeCompleto", wire: "DepNomeCompleto", shape: Shape::Leaf },
    Field { element: "DepNomeParlamentar", wire: "DepNomeParlamentar", shape: Shape::Leaf },
    Field { element: "DepCPDes", wire: "DepCPDes", shape: Shape::Leaf },
    Field { element: "LegDes", wire: "LegDes", shape: Shape::Leaf },
    Field { element: "DepGP", wire: "DepGP", shape: Shape::Items(Spec::Affiliation) },
    Field { element: "DepSituacao", wire: "DepSituacao", shape: Shape::Items(Spec::Situation) },
];

/// One `DepGP[]` affiliation. `gpSigla` is the roster's lowercase spelling;
/// the registry's `GpSigla` is the same letters in a DIFFERENT level, which
/// is why the map is level-scoped instead of one flat name table.
pub static AFFILIATION: [Field; 3] = [
    Field { element: "gpSigla", wire: "gpSigla", shape: Shape::Leaf },
    Field { element: "gpDtInicio", wire: "gpDtInicio", shape: Shape::Leaf },
    Field { element: "gpDtFim", wire: "gpDtFim", shape: Shape::Leaf },
];

/// One `DepSituacao[]` seat situation (`Efetivo`, `Suplente`, …).
pub static SITUATION: [Field; 1] = [
    Field { element: "sioDes", wire: "sioDes", shape: Shape::Leaf },
];

/// One `DadosRegistoBiografico` biographic record.
pub static REGISTRY_ENTRY: [Field; 3] = [
    Field { element: "CadId", wire: "CadId", shape: Shape::NumericId },
    Field { element: "CadNomeCompleto", wire: "CadNomeCompleto", shape: Shape::Leaf },
    Field { element: "CadDeputadoLegis", wire: "CadDeputadoLegis", shape: Shape::Items(Spec::RegistryLegislature) },
];

/// One `CadDeputadoLegis[]` seat-history entry.
pub static REGISTRY_LEGISLATURE: [Field; 4] = [
    Field { element: "LegDes", wire: "LegDes", shape: Shape::Leaf },
    Field { element: "CeDes", wire: "CeDes", shape: Shape::Leaf },
    Field { element: "GpSigla", wire: "GpSigla", shape: Shape::Leaf },
    Field { element: "ParSigla", wire: "ParSigla", shape: Shape::Leaf },
];
