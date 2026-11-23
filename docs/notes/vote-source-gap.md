# Vote-source gap — what the AR actually publishes, per legislature

**Owner:** t5-ingestion-current (seeded here) · **Completed by:** t6-ingestion-backfill
**Binding context:** `docs/specs/backend-v0/AMENDMENTS.md` A3/A4, SPEC FR-6/FR-9/FR-13/FR-31,
NFR-3/NFR-11, API_CONTRACT §4/§5.5/§5.7/§5.8.

This file is the record of *which carrier holds which vote granularity*. A backfill batch is not
"complete" until its row here is filled (A3 step 3), and `ingestion_freshness.row_count_detail`
(AMENDMENTS A4 §5 — `voto_roll_call`, `voto_recorded_divergence`, `divergence_skipped`,
`skip_reasons`) is the machine-readable signal (A3 step 4, A4 §7).

## Summary of the finding

The AR open-data **JSON** exports state roll calls at the **result and party-block level**, and —
per AMENDMENTS A4 — additionally **name the individual deputies who voted apart from their group**
inside the `detalhe` HTML (`Nome (SIGLA)` items). Nothing in the JSON states a complete named
ballot list (`DetalheVotacao`: 0 occurrences in the live XVII export). PTrack therefore publishes,
for the current legislature: `votacao` rows (every roll call), `party_block_votes` rows (the group
tallies as published, with `member_count` where stated), and `voto` rows **only** for explicitly
printed individuals — never expanded from a party tally (NFR-3; FR-28's cross-check stays
non-circular).

## Evidence (live portal, 2026-11-23, runtime-discovered token URLs)

| Legislature | File (discovered, never constructed) | Roll-call carrier | Deputy ballots? | Verified element names |
|---|---|---|---|---|
| XVII (current) | `Iniciativas<Leg>_json.txt` via `DAIniciativas.aspx` | `IniEventos[].Votacao[]` — 2 337 entries over 2 366 iniciativas | **no full lists; named divergers only** | `id`, `data`, `descricao`, `detalhe` (group tallies + named divergers HTML), `resultado`, `reuniao`, `tipoReuniao`, `unanime`, `ausencias` (party acronyms), `publicacao[]` (`pubTipo`, `pubNr`, `pubdt`, `URLDiario`) |
| XVI | same family | `IniEventos[].Votacao[]` — 1 436 entries | **no** (group level; diverger scan pending in t6) | identical key set |
| XV | same family | `IniEventos[].Votacao[]` — 2 583 entries | **no** (group level; diverger scan pending in t6) | identical key set |
| XVII | `InformacaoBase<Leg>_json.txt` | — (roster: `DetalheLegislatura`, `GruposParlamentares`, `Deputados[]`, `CirculosEleitorais`, `SessoesLegislativas`) | no | no vote fields at all |
| XVII | `RegistoBiografico<Leg>_json.txt` | — (bio records: `CadId`, `CadNomeCompleto`, `CadDeputadoLegis[]`) | no | no vote fields at all |

Counts are the AR's own numbers as fetched on that date; the fetched bodies are auditable:
`select dataset, source_url, fetched_at, length(payload) from raw_fetch order by id desc;`

### A4 §1 item-shape census (full raw-cached XVII `Iniciativas` export, 2 022 `detalhe` bodies)

| Printed shape | Live occurrences | Destination |
|---|---|---|
| bare acronym (`PSD`, `CDS-PP`) | 19 804 | `party_block_votes`, `member_count NULL` |
| count-acronym (`86-PSD`, `12-PS`) | 123 | `party_block_votes` **with** `member_count` (A4 §2 defect fix) |
| name + parenthetical acronym (`Rui Rocha (IL)`) | 142 items over 35 roll calls | `voto` `vote_source='recorded_divergence'` (identity resolution: see open item 4) |
| chair/presiding/"presente" label lines | 0 | `non_person_label` (fixture-tested) |
| bare-number lines (`A Favor: 212`) | 0 | dropped noise-free (A4 §2) |
| `DetalheVotacao` (full nominal list) | **0** — A4's "~7 of 2166" claim did not reproduce on the current export (2 337 roll calls); the largest printed list is 13 names | `voto_roll_call` stays 0 for XVII until a payload states lists |

### `fich=` family probe (A3 step 1) — result: no dedicated votações export

Every `DA*.aspx` page linked from `DadosAbertos.aspx` was scraped and the `fich=` names of its
newest legislature folder enumerated (19 pages, 17 with folders):

```
DABoletimInformativo   AgendaParlamentar_json            DAInformacaoBase    InformacaoBase<Leg>_json
DAatividades           Atividades<Leg>_json              DAIniciativas       Iniciativas<Leg>_json
DAatividadeDeputado    AtividadeDeputado<Leg>_json       DAIntervencoes      Intervencoes<Leg>_json
DAComposicaoOrgaos     OrgaoComposicao<Leg>_json         DAOE                OE2026Or_json, OEPropostasAlteracao2026Or_json, ...
DADelegacoesEventuais  DelegacaoEventual<Leg>_json       DAPeticoes          Peticoes<Leg>_json
DADelegacoesPermanentes DelegacaoPermanente<Leg>_json    DAPerguntasRequerimentos  Requerimentos<Leg>_json
DADiplomasAprovados    Diplomas<Leg>_json               DARegistoBiografico RegistoBiografico<Leg>_json
DAGPA                  GrupoDeAmizade<Leg>_json         DAReunioesVisitas   ReunioesVisitas<Leg>_json
DACooperacaoParlamentar (no folders)                     DAdar               (series folders, no json fich — XML/DAR branch)
```

**No `Votacoes*` family exists.** A4 closed the question: the AR DAR open data is **narrative**
text and its parsing for nominal votes is **out of v0 scope (backlog)**; session PDFs are
party-level. `votacao.publication` (also `URLDiario`) is stored per roll call so a future pass can
attach gazette votes to a known roll call without duplicating it.

Out-of-scope datasets that could hold ballots (`AtividadeDeputado`, `Intervencoes`) are NOT to be
pulled in to rescue FR-13 without a user decision (SPEC §1, A3/A4 prohibitions).

## Per-deputado vote coverage (v0)

PTrack publishes only what the Assembleia da República records nominally. For each legislature the
deputy-level records consist of (1) **recorded divergences** — individual deputies explicitly named
in the official `detalhe` of a roll call as having voted apart from their group, and (2) **full
nominal roll calls** — the small number of votes the AR publishes with a complete named ballot list.
All other roll calls are published by the AR **at group level** (`party_block_votes` tallies plus
stated absences) and are served that way: `/api/v1/iniciativas/{id}/votos` lists the named
individuals for those votes, and `votes_summary` is absent because no complete named tally exists
to summarise. **An empty or short vote list for an iniciativa therefore means "the AR did not
record individual ballots", not "no one voted".** Full nominal data for the remaining roll calls is
not available from any AR open-data source (the DAR series is narrative and its parsing is
deliberately out of v0 scope; session PDFs are party-level); it is tracked as backlog.

Counts for the current legislature, taken from `ingestion_freshness.row_count_detail` (dataset
`iniciativas`, legislature `XVII`, run 2026-11-23T23:05Z), not hand-written:

> votacao 2 337, roll-call ballots 0, recorded divergences 0, divergences skipped 142 (reasons:
> unknown_deputy 142 — see open item 4), source:
> `…/webutils/docs/doc.txt?path=…&fich=IniciativasXVII_json.txt` / `votacao.publication`
> (137 non-NULL gazette references).

## Consequences for v0 (all contract-conformant, no fake data)

| Surface | Behaviour today | Why |
|---|---|---|
| `GET /api/v1/iniciativas/{id}/votos` | `200` with `data: []` | the iniciativa exists; only its ballots are unpublished |
| `GET /api/v1/deputados/{id}/votos` | `200` with `data: []` | same |
| `GET /api/v1/iniciativas/{id}` → `votes_summary` | `null` | §5.7 marks it optional; a tally from partial data is a data lie (A4 §6) |
| `votacao` | populated (2 337 rows for XVII) | roll calls are stated |
| `party_block_votes` | populated (19 953 rows; 123 with `member_count`) | group tallies are stated verbatim |
| `voto` | empty for XVII | printed names do not match the official `name_norm` (open item 4); ballots are skipped, never guessed (A4) |

## Parser posture (t5, and mandatory for t6)

1. `voto` rows are written **only** from payload fields that state a deputy's ballot: full nominal
   lists under `DetalheVotacao` (fixture-tested — the live export currently carries none), and A4
   named divergers via `parse_json/vote/divergers`, each row with mandatory `provenance`.
2. A partial ballot list is published as stated; entries with no cad id are dropped and counted —
   never completed from the party bloc.
3. Party blocks map **only** to `party_block_votes`, never into `voto`, never into `votes_summary`;
   `votes_summary` is published only for roll calls whose ballots are all `vote_source='roll_call'`
   (A4 §6 — enforced by t4).
4. `detalhe`'s HTML is not copied into any column: the raw body is the archive (FR-8).
5. A roll call with no date of its own is dated from its parent event; never `NULL` (`vote_date`
   is NOT NULL), and never guessed otherwise.
6. Every skipped printed item is counted under an A4 reason code with one example fragment in the
   CLI run summary (AC11); a malformed `detalhe` is a warning, never an error.

## Open items for tech-lead / t6

1. **FR-6 table vs block labels.** `domain::vote::from_raw` maps the *ballot* vocabulary
   (`favoravel`, `contra`, `abst*`, `ausente`, `faltou`, `nao votou`). The *block* vocabulary the
   Iniciativas JSON publishes is `A Favor` / `Contra` / `Abstenção` / `Ausência`, so `A Favor` and
   `Ausência` land as `vote='other'` with the published label preserved in `raw_vote` (contract §4
   behaviour; 11 393 live rows). Fixing it means extending the single mapping table in
   `domain/vote.rs` (t1's file): a tech-lead call, not an ingestion-local second table.
2. **Per-deputy page URLs.** `deputado.source_url` is `NULL` for the current legislature: neither
   `InformacaoBase` nor `RegistoBiografico` publishes a per-person URL, and constructing
   `Biografia.aspx?BID=<cadid>` offline is forbidden (FR-7); the dataset page is stored instead.
3. **`legislatura.id` is the roman sigla** (`XVII`) — the only identifier present in every file
   family. `DataInicioleg` is the legislature start; `DataFimleg` is a **session** boundary and is
   NOT written as `legislatura.end_date`.
4. **Diverger identity: printed names are parliamentary SHORT names.** The live XVII census shows
   `detalhe` prints e.g. `Rui Rocha (IL)` while `deputado.name`/`name_norm` store the full official
   name `Rui Nuno de Oliveira Garcia da Rocha`. A4 §3's exact `norm(name)`-against-`name_norm`
   lookup therefore resolves 0 of 142 printed individuals (all skipped-and-logged
   `unknown_deputy`, exit 0, no invented rows — the mandated graceful behaviour). The AR does
   publish the link: `InformacaoBase` carries `DepNomeParlamentar` per person alongside
   `DepNomeCompleto`. Resolution options (tech-lead call, NOT an ingestion-local drift):
   (a) store `DepNomeParlamentar` and index divergers against BOTH published spellings — still a
   lookup of officially-stated data, no guessing, but it extends A4 §3's key set;
   (b) keep exact-full-name matching and let the XVII divergers stay skipped. Until ruled, the
   machine-readable signal stands: `row_count_detail.voto_recorded_divergence = 0`,
   `divergence_skipped = 142`.
5. **t6** inherits: the deputy-index ordering rule (deputados before iniciativas per legislature),
   per-legislature divergence censuses, and the `row_count_detail` reporting here; DAR narrative
   parsing stays out of scope (backlog).
