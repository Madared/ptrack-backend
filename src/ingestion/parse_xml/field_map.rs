//! The per-family field map of the historical AR XML exports (FR-9):
//! `const` tables saying which XML element at which level publishes which
//! key of the AR's own JSON wire shape. Adding a legislature that renames
//! an element is adding a table row, not a code path.
//!
//! Why the map is level-scoped instead of inferred:
//! * .NET serializes every list as a wrapper element holding items named
//!   after the item TYPE (`<Votacao>` → `<pt_gov_ar_objectos_VotacaoOut>`),
//!   while a single nested object (`<IniAutorOutros>`) looks identical when
//!   it carries one child. The table declares which is which, so nothing
//!   about the official record is guessed (NFR-11).
//! * `gpSigla` (a roster affiliation) and `GpSigla` (a seat-history entry)
//!   are the same letters in two levels with two different JSON spellings;
//!   a flat name table could not tell them apart.
//!
//! Names are matched case-insensitively and published under the spelling
//! the AR's own JSON export uses: the published XSD declares `iniNr` /
//! `votacao` where every measured export (II, V, IX, XI, XVI, XVII) emits
//! `IniNr` / `Votacao` — the casing drift FR-9 names, absorbed here.
//!
//! An element that is neither published nor [`FieldMap::skip`]ed is counted
//! as shape drift, so a legislature that renames a field is loud in the run
//! log instead of silently publishing an empty title.

use crate::ingestion::Source;
use crate::ingestion::parse_xml::{gazette, initiative, noise, roster};

/// What one element at one level of the document holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A leaf value; empty or self-closed means "the AR states nothing".
    Leaf,
    /// A leaf .NET may spell as a float id (`3230.0` is `3230`): the JSON
    /// carrier of the same record serves an integer, and one person must
    /// keep one id across the two carriers (AD-6).
    NumericId,
    /// A single nested object; its children map through the named level.
    Object(Spec),
    /// A list; every child element is one item mapped through the named
    /// level, and the item element's own type name carries no meaning.
    Items(Spec),
    /// A list of strings (`<ausencias><string>PEV</string></ausencias>`).
    Strings,
}

/// One row of the map: an XML element, the wire key it publishes, its shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// XML element name, matched case-insensitively.
    pub element: &'static str,
    /// The key the AR's own JSON export uses for the same value.
    pub wire: &'static str,
    /// How its content reads.
    pub shape: Shape,
}

/// The levels of the historical documents the map knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spec {
    /// One `Iniciativas<Leg>.xml` record.
    Initiative,
    /// One `IniEventos[]` trail phase.
    Event,
    /// One `Votacao[]` roll call.
    RollCall,
    /// One stated `DetalheVotacao[]` ballot (A3.1: inert until observed).
    Ballot,
    /// One `publicacao[]` gazette reference (see [`crate::ingestion::parse_xml::gazette`]).
    Publication,
    /// One `IniAutorDeputados[]` named author deputy.
    AuthorDeputy,
    /// One `IniAutorGruposParlamentares[]` authoring group.
    AuthorGroup,
    /// The children of the single `IniAutorOutros` authoring entity.
    AuthorOther,
    /// One `Links[]` document reference.
    Link,
    /// The `Legislatura` document root of `InformacaoBase<Leg>.xml`.
    BaseInformation,
    /// Its `DetalheLegislatura` object.
    LegislatureDetail,
    /// One `GruposParlamentares[]` parliamentary group.
    Group,
    /// One `DadosDeputadoOrgaoPlenario` deputy record.
    Deputy,
    /// One `DepGP[]` group affiliation.
    Affiliation,
    /// One `DepSituacao[]` seat situation.
    Situation,
    /// One `DadosRegistoBiografico` biographic record.
    RegistryEntry,
    /// One `CadDeputadoLegis[]` seat-history entry.
    RegistryLegislature,
}

/// How a family's document root reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Root {
    /// `ArrayOf…` root: each child element is one record of the level.
    Records(Spec),
    /// One object root (`<Legislatura>`), children mapped through the level.
    Object(Spec),
}

/// The map of one file family of one legislature number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldMap {
    /// Which portal file family the body comes from.
    pub source: Source,
    /// Legislature number the map was chosen for (drift messages).
    pub legislature: i32,
}

impl FieldMap {
    /// The map FR-9 asks for: the table of one legislature of one family.
    /// Today every measured legislature shares the shape, so the number
    /// selects nothing yet — it is the key a renamed legislature hangs on.
    pub const fn for_legislature(source: Source, legislature: i32) -> FieldMap {
        FieldMap { source, legislature }
    }

    /// The root element name the family's document is expected to open,
    /// checked by the streamer so an HTML error page is a loud failure
    /// instead of a document of nulls.
    pub fn root_element(&self) -> &'static str {
        match self.source {
            Source::Initiatives => "ArrayOfPt_gov_ar_objectos_iniciativas_DetalhePesquisaIniciativasOut",
            Source::GroupInfo => "Legislatura",
            Source::BioRegistry => "ArrayOfDadosRegistoBiografico",
        }
    }

    /// How that root reads.
    pub fn root(&self) -> Root {
        match self.source {
            Source::Initiatives => Root::Records(Spec::Initiative),
            Source::GroupInfo => Root::Object(Spec::BaseInformation),
            Source::BioRegistry => Root::Records(Spec::RegistryEntry),
        }
    }

    /// The row of one level whose XML name matches `element` (any casing).
    pub fn lookup(&self, spec: Spec, element: &str) -> Option<&'static Field> {
        Self::table(spec, self.legislature)
            .iter()
            .find(|field| field.element.eq_ignore_ascii_case(element))
    }

    /// True for known upstream noise: elements no served dataset reads, so
    /// their subtrees are pruned without a drift warning. Data, not code —
    /// a new noise element is one more name.
    pub fn skip(&self, element: &str) -> bool {
        noise::is_noise(element)
    }

    /// True when `element` is this family's document root: an HTML error
    /// page or a wrong family fails the run instead of publishing nulls.
    pub fn is_root(&self, element: &str) -> bool {
        element.eq_ignore_ascii_case(self.root_element())
    }

    /// The family's own document name, for the failure message of a run.
    pub fn document_name(&self) -> &'static str {
        match self.source {
            Source::Initiatives => "Iniciativas",
            Source::GroupInfo => "InformacaoBase",
            Source::BioRegistry => "RegistoBiografico",
        }
    }

    /// The fields of one level for one legislature: the number is what
    /// makes this the per-legislature table, and
    /// [`initiative::record`] is where a renamed legislature is added.
    fn table(spec: Spec, legislature: i32) -> &'static [Field] {
        use Spec as S;
        match spec {
            S::Initiative => initiative::record(legislature),
            S::Event => &initiative::EVENT,
            S::RollCall => &initiative::ROLL_CALL,
            S::Ballot => &initiative::BALLOT,
            S::Publication => &gazette::PUBLICATION,
            S::AuthorDeputy => &initiative::AUTHOR_DEPUTY,
            S::AuthorGroup => &initiative::AUTHOR_GROUP,
            S::AuthorOther => &initiative::AUTHOR_OTHER,
            S::Link => &initiative::LINK,
            S::BaseInformation => &roster::BASE_INFORMATION,
            S::LegislatureDetail => &roster::LEGISLATURE_DETAIL,
            S::Group => &roster::GROUP,
            S::Deputy => &roster::DEPUTY,
            S::Affiliation => &roster::AFFILIATION,
            S::Situation => &roster::SITUATION,
            S::RegistryEntry => &roster::REGISTRY_ENTRY,
            S::RegistryLegislature => &roster::REGISTRY_LEGISLATURE,
        }
    }
}

