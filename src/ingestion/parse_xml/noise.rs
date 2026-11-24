//! The noise half of the field map (FR-9): elements the historical AR
//! exports publish that no served dataset reads. They are pruned without a
//! drift warning — a new one is one more name in this const list, which is
//! why it lives beside the field map instead of inside a code path.
//!
//! Measured across the II, V, IX, XI, XVI and XVII exports: attachments and
//! their rotation-token links, committee and agenda bookkeeping, debate and
//! speaker records (DAR narrative is out of v0 by A3), cross references,
//! opinion documents, gazette page markers (the reference itself is
//! published; see `gazette`) and roster administration.

/// True when `element` is known upstream noise, any casing.
pub fn is_noise(element: &str) -> bool {
    SKIP.iter().any(|name| name.eq_ignore_ascii_case(element))
}

/// Elements measured across the II→XVII exports that no served dataset
/// reads: attachments and their rotation-token links, committee and agenda
/// bookkeeping, debate and speaker records (DAR narrative is out of v0 by
/// A3), cross references, opinion documents, gazette page markers (the
/// reference itself is published — see `gazette`) and roster administration.
const SKIP: &[&str] = &[
    "IniAnexos", "anexoNome", "anexoFich", "IniLinkTexto", "IniTextoSubst", "IniTextoSubstCampo",
    "Documentos", "DocsOut", "TipoDocumento", "link", "linkVideo", "LinksVideos", "TextosAprovados",
    "AnexosFase", "Comissao", "ComissoesIniOut", "ComissoesOut", "AccId", "IdComissao", "Competente",
    "Numero", "DataDistribuicao", "DataDistruibuicaoSubcomissao", "DistribuicaoSubcomissao",
    "DataAgendamentoPlenario", "DataAgendamentoDiscussao", "DataReqAgendamentoPlenario",
    "GpAgendamentoPlenario", "AguardaAgendamentoPlenario", "DataRelatorio", "Prorrogado", "Sessao",
    "Remessas", "numeroOficio", "tipoRemessa", "DataRemessa", "DataEntrada", "DataDocumento",
    "Audicoes", "Audiencias", "ActId", "ActividadesRelacionadasOut", "PcpublicasConjuntas", "Tipo",
    "Intervencoesdebates", "IntervencoesOut", "oradores", "deputadosOradores", "convidados",
    "OradoresOut", "sumario", "horaInicio", "horaTermo", "faseSessao", "dataReuniaoPlenaria",
    "debateDtReu", "Cargo", "governo", "membrosGoverno", "dcl", "honra", "assunto", "autor",
    "IniciativasConjuntas", "DiscussaoConjunta", "Peticoes", "PeticoesConjuntas", "PropostasAlteracao",
    "IniciativasOrigem", "IniciativasOriginadas", "IniciativasEuropeias", "DadosGeraisOut", "nr",
    "leg", "sel", "titulo", "idInt", "PedidosParecer", "PareceresRecebidos", "pareceres_Out",
    "MotivoNaoParecer", "DataMotivoNaoParecer", "DatainicioApreciacaoPublica", "DatafimApreciacaoPublica",
    "Relatores", "RelatoresOut", "DepCPId", "sioDtInicio", "sioDtFim", "RecursoGP", "RecursoDeputados", "DepId",
    "gpId", "idPag", "DataAgendamentoDiscussao", "TipoDocumento", "DataDocumento", "OevId", "OevTextId", "EvtId", "CodigoFase", "num", "numero", "pubTp", "pubLeg", "pubSL", "pag", "idPag", "pagFinalDiarioSupl",
    "supl", "obs", "idAct", "idDeb", "Publicacao", "PublicacaoFase", "PublicacaoRelatorio",
    "SiglaAntiga", "SessoesLegislativas", "numSessao", "DataInicio", "DataFim", "CirculosEleitorais",
    "cpId", "cpDes", "DadosCirculoEleitoralList", "DepCargo", "DadosCargoDeputado", "Videos",
    "CadActividadeOrgaos", "DadosCargosFuncoes", "FunId", "FunDes", "FunOrdem", "FunAntiga",
    "Habilitacoes", "HabTipoId", "HabTipo", "Orgaos", "OrgId", "OrgSigla", "OrgDes", "ParDes",
    "GpDes", "CadDtNascimento", "CadSexo", "Profissao", "CadProfissao", "DadosDeputadoOrgaoPlenario",
    "DadosRegistoBiografico", "DadosDeputadoLegis", "SioId", "siopeId", "CeId", "ParId", "GpId",
    "iniAutorComissao", "IniciativasIniciativa", "idDiario",
];
