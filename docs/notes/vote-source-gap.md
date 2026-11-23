# Vote-source gap — what the AR actually publishes, per legislature

**Owner:** t5-ingestion-current (seeded here) · **Completed by:** t6-ingestion-backfill
**Binding context:** `docs/specs/backend-v0/AMENDMENTS.md` A3, SPEC FR-6/FR-9/FR-13/FR-31,
NFR-3/NFR-11, API_CONTRACT §4/§5.5/§5.7/§5.8.

This file is the record of *which carrier holds which vote granularity*. A backfill batch is not
"complete" until its row here is filled (A3 step 3), and `ingestion_freshness.row_count` for the
`voto` granularity is the machine-readable signal (A3 step 4).

## Summary of the finding

The AR open-data **JSON** exports state roll calls at the **result and party-block level only**.
They do **not** state how any individual deputy voted. PTrack therefore publishes, for the current
legislature: `votacao` rows (every roll call), `votacao_partido` rows (the group tallies as
published), and **zero** `voto` rows — because writing deputy ballots from a party tally would be
inferred data presented as an official record (NFR-3), and would make FR-28's independent
cross-check circular.

## Evidence (live portal, 2026-11-23, runtime-discovered token URLs)

| Legislature | File (discovered, never constructed) | Roll-call carrier | Deputy ballots? | Verified element names |
|---|---|---|---|---|
| XVII (current) | `Iniciativas<Leg>_json.txt` via `DAIniciativas.aspx` | `IniEventos[].Votacao[]` — 2 337 entries over 2 366 iniciativas | **no** | `id`, `data`, `descricao`, `detalhe` (party-level HTML), `resultado`, `reuniao`, `tipoReuniao`, `unanime`, `ausencias` (party acronyms), `publicacao[]` (`pubTipo`, `pubNr`, `pubdt`, `URLDiario`) |
| XVI | same family | `IniEventos[].Votacao[]` — 1 436 entries | **no** | identical key set |
| XV | same family | `IniEventos[].Votacao[]` — 2 583 entries | **no** | identical key set |
| XVII | `InformacaoBase<Leg>_json.txt` | — (roster: `DetalheLegislatura`, `GruposParlamentares`, `Deputados[]`, `CirculosEleitorais`, `SessoesLegislativas`) | no | no vote fields at all |
| XVII | `RegistoBiografico<Leg>_json.txt` | — (bio records: `CadId`, `CadNomeCompleto`, `CadDeputadoLegis[]`) | no | no vote fields at all |

Counts are the AR's own numbers as fetched on that date; the fetched bodies are auditable:
`select dataset, source_url, fetched_at, length(payload) from raw_fetch order by id desc;`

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

**No `Votacoes*` family exists.** The only remaining candidate carrier of nominal (per-deputy)
votes is the **DAR** series (`DAdar.aspx`, XML + XSD, XI→current), which FR-9 already obliges t6 to
parse; the plenary gazette is the official record of named votes. The `publicacao` reference
(also `URLDiario`) is stored per roll call in `votacao.publication` precisely so t6 can attach DAR
nominal votes to a known `votacao` instead of creating duplicate roll calls.

Out-of-scope datasets that could hold ballots (`AtividadeDeputado`, `Intervencoes`) are NOT to be
pulled in to rescue FR-13 without a user decision (SPEC §1, A3 prohibitions).

## Consequences for v0 (all contract-conformant, no fake data)

| Surface | Behaviour today | Why |
|---|---|---|
| `GET /api/v1/iniciativas/{id}/votos` | `200` with `data: []` | the iniciativa exists; only its ballots are unpublished |
| `GET /api/v1/deputados/{id}/votos` | `200` with `data: []` | same |
| `GET /api/v1/iniciativas/{id}` → `votes_summary` | `null` | §5.7 marks it optional; counts would be inferred |
| `votacao` | populated (2 337 rows for XVII) | roll calls are stated |
| `votacao_partido` | populated (20 095 rows for XVII) | group tallies are stated verbatim |
| `voto` | empty for XVII | no ballot carrier in the JSON (A3) |

## Parser posture (t5, and mandatory for t6)

1. `voto` rows are written **only** from payload fields that state a deputy's ballot. The parser
   already handles the documented optional shape (`DetalheVotacao` / `detalheVotacao` /
   `DetalhesVotacao`, each entry with a cad id + vote string + optional acronym), so a payload that
   does carry ballots is consumed without a code change — fixture-tested
   (`src/ingestion/fixtures/iniciativas_ballots.json.txt`).
2. A partial ballot list is published as stated; entries with no cad id are dropped and counted —
   never completed from the party bloc.
3. Party blocks map **only** to `votacao_partido`, never into `voto`, never into `votes_summary`.
4. `detalhe`'s HTML is not copied into any column: the raw body is the archive (FR-8).
5. A roll call with no date of its own is dated from its parent event; never `NULL` (`vote_date`
   is NOT NULL), and never guessed otherwise.

## Open items for tech-lead / t6

1. **FR-6 table vs block labels.** `domain::vote::from_raw` maps the *ballot* vocabulary
   (`favoravel`, `contra`, `abst*`, `ausente`, `faltou`, `nao votou`). The *block* vocabulary the
   Iniciativas JSON publishes is `A Favor` / `Contra` / `Abstenção` / `Ausência`, so `A Favor` and
   `Ausência` currently land as `vote='other'` with the published label preserved in `raw_vote`
   (contract §4 behaviour — honest but coarse). Fixing it means extending the single mapping table
   in `domain/vote.rs` (t1's file, golden-tested): a tech-lead call, not an ingestion-local second
   table. Ingestion logs `unmapped AR block label: …` for exactly these two spellings.
2. **Per-deputy page URLs.** `deputado.source_url` is `NULL` for the current legislature: neither
   `InformacaoBase` nor `RegistoBiografico` publishes a per-person URL, and building
   `Biografia.aspx?BID=<cadid>` offline is a constructed AR address (the record should say where it
   came from, so t5 stores the dataset page instead of guessing). t3 should render the dataset page
   fallback (the row's `source_url` is NULL, so `/deputados/{id}` needs the contract fallback
   decision).
3. **`legislatura.id` is the roman sigla** (`XVII`), the only legislature identifier present in
   every file family (`IniLeg`, `LegDes`, folder title). `DetalheLegislatura.id` (`"108"`) is an AR
   internal id that appears in no other file, so it cannot be the join key without inventing a
   lookup. `DataInicioleg` is used as the legislature start; `DataFimleg` is a **session** boundary
   and is NOT written as `legislatura.end_date` (only the reference dataset states an end).
4. **t6 must**: parse the DAR XML (XI→current) for nominal votes, join through
   `votacao.publication` + legislature + date, fill `voto` (+ `party_acronym` at vote time), and
   update this table per legislature. If a legislature yields no deputy-level ballots anywhere,
   record it here and let `row_count` for `voto` say so; do not invent.
