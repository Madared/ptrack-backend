# Vote-source gap — what the AR actually publishes, per legislature

**Owner:** t5-ingestion-current (seeded here) · **Completed by:** t6-ingestion-backfill
**Binding context:** `docs/specs/backend-v0/AMENDMENTS.md` A3/A4/A4.1, SPEC FR-6/FR-9/FR-13/FR-31,
NFR-3/NFR-11, API_CONTRACT §4/§5.5/§5.7/§5.8.

This file is the record of *which carrier holds which vote granularity*. A backfill batch is not
"complete" until its row here is filled (A3 step 3), and `ingestion_freshness.row_count_detail`
(AMENDMENTS A4 §5 / A4.1 §3 — `ballot_roll_call`, `ballot_recorded_divergence`, `divergence_skipped`,
`resolved_by`, `skip_reasons`) is the machine-readable signal.

## Summary of the finding

The AR open-data **JSON** exports state roll calls at the **result and party-block level**, and
name — inside the `detalhe` HTML — the individual deputies who voted apart from their group. Those
printed names are the AR's **parliamentary short names** (`Rui Rocha`), not the official full names
(`Rui Nuno de Oliveira Garcia da Rocha`); `InformacaoBase` publishes both
(`DepNomeParlamentar`: stated on 1 446 of 1 446 `Deputados[]` records), which is why A4.1 indexes
the second spelling. PTrack publishes for the current legislature: `votacao` rows (every roll
call), `party_block_votes` rows (group tallies as published, `member_count` where stated), and
`voto` rows for the **142 printed divergers of XVII, all 142 resolved** through the parliamentary
key — never expanded from a tally, never guessed (NFR-3; FR-28's cross-check stays non-circular).
Full nominal ballot lists: **measured 0** occurrences in the current export.

## Evidence (live portal, 2026-11-23, runtime-discovered token URLs)

| Legislature | File (discovered, never constructed) | Roll-call carrier | Deputy ballots? | Verified element names |
|---|---|---|---|---|
| XVII (current) | `Iniciativas<Leg>_json.txt` via `DAIniciativas.aspx` | `IniEventos[].Votacao[]` — 2 337 entries over 2 366 iniciativas | **no nominal lists; 142 printed divergers, 142 resolved** | `id`, `data`, `descricao`, `detalhe` (group tallies + named divergers HTML), `resultado`, `reuniao`, `tipoReuniao`, `unanime`, `ausencias` (party acronyms), `publicacao[]` (`pubTipo`, `pubNr`, `pubdt`, `URLDiario`) |
| XVI | same family | `IniEventos[].Votacao[]` — 1 436 entries | diverger scan pending (t6) | identical key set |
| XV | same family | `IniEventos[].Votacao[]` — 2 583 entries | diverger scan pending (t6) | identical key set |
| XVII | `InformacaoBase<Leg>_json.txt` | — (roster: `DetalheLegislatura`, `GruposParlamentares`, `Deputados[]` with `DepNomeCompleto` + `DepNomeParlamentar`, `CirculosEleitorais`, `SessoesLegislativas`) | no | no vote fields at all |
| XVII | `RegistoBiografico<Leg>_json.txt` | — (bio records: `CadId`, `CadNomeCompleto`, `CadDeputadoLegis[]`) | no | no vote fields; **no `CadNomeParlamentar`** (measured 0) |

Counts are the AR's own numbers as fetched on that date; the fetched bodies are auditable:
`select dataset, source_url, fetched_at, length(payload) from raw_fetch order by id desc;`

### A4 §1 item-shape census (full raw-cached XVII `Iniciativas` export, 2 022 `detalhe` bodies)

| Printed shape | Live occurrences | Destination |
|---|---|---|
| bare acronym (`PSD`, `CDS-PP`) | 19 804 | `party_block_votes`, `member_count NULL` |
| count-acronym (`86-PSD`, `12-PS`) | 123 | `party_block_votes` **with** `member_count` (A4 §2 defect fix) |
| name + parenthetical acronym (`Rui Rocha (IL)`) | 142 items over 35 roll calls | `voto` `vote_source='recorded_divergence'`, `name_key='parliamentary_name'` |
| chair/presiding/"presente" label lines | 0 | `non_person_label` (fixture-tested) |
| bare-number lines (`A Favor: 212`) | 0 | dropped noise-free (A4 §2) |
| `DetalheVotacao` (full nominal list) | **measured 0 of 2 337 roll calls** — A4's "~7 of 2166" premise did not reproduce; largest printed list is 13 names (one party's diverger block, not a roll call) | generic path kept for t6 (fixture-tested, inert); `ballot_roll_call` is 0 for XVII |

### A4.1 resolution over the live payload (run 2026-11-23T23:37Z)

- Printed diverger items: **142** → resolved **142 (100 %, ≥ 90 % gate met)**, `skip_reasons` empty.
- `resolved_by`: `full_name 0, parliamentary_name 142` — every printed name is the parliamentary
  spelling; the official-name path stays as the first-precedence key and is exercised by fixtures.
- `short_name` stored for 263 of 271 XVII deputies (97 %); the remaining 8 publish no *different*
  short name and correctly store NULL (A4.1 1b) — 0 rows where `short_name_norm = name_norm`.
  (Measurement of the 0052 per-person columns, kept as recorded; from `0061` the same fact is one
  row per roster — see the t6b section below.)
- `unknown_deputy` dropped from 142 (pre-A4.1 run) to **0**.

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

**No `Votacoes*` family exists.** A4.1 closed the question: the AR DAR open data is **narrative**
text and parsing it for nominal votes is **out of v0 scope (backlog)**; session PDFs are
party-level. `votacao.publication` (also `URLDiario`) is stored per roll call so a future pass can
attach gazette votes to a known roll call without duplicating it.

Out-of-scope datasets that could hold ballots (`AtividadeDeputado`, `Intervencoes`) are NOT to be
pulled in to rescue FR-13 without a user decision (SPEC §1, A3/A4 prohibitions).

## Per-deputado vote coverage (v0)

PTrack publishes only what the Assembleia da República records nominally. Deputy-level records
consist of **recorded divergences** — individuals explicitly named in a roll call's official
`detalhe` as having voted apart from their group, resolved to a deputy by official full name or
published parliamentary name — plus any **full nominal roll call** the AR prints. All other roll
calls are published **at group level** (`party_block_votes` tallies and stated absences) and are
served that way. **An empty or short vote list means "the AR did not record individual ballots",
not "no one voted".** Full nominal data is not available from any AR open-data source (DAR is
narrative and out of v0 scope; session PDFs are party-level); it is tracked as backlog.

Counts for the current legislature, taken from `ingestion_freshness.row_count_detail` (dataset
`iniciativas`, legislature `XVII`, run 2026-11-23T23:37Z), never hand-written:

> roll_call 2 337, ballot_roll_call 0, ballot_recorded_divergence 142 (resolved_by: full_name 0,
> parliamentary_name 142), divergence_skipped 0 (skip_reasons: none), source:
> `…/webutils/docs/doc.txt?path=…&fich=IniciativasXVII_json.txt` / `votacao.publication`
> (137 non-NULL gazette references). The key names are the A4 §5 English set (A5 D2).

## t6 backfill census — per-legislature rows (live runs, 2026-11-24, read from `ingestion_freshness.row_count_detail`, never hand-written)

| Legislature | carrier (discovered) | initiative | roll_call | ballot_roll_call | ballot_recorded_divergence | resolved_by | divergence_skipped | party_block_vote | initiative_event |
|---|---|---|---|---|---|---|---|---|---|
| XVII (current) | `…/doc.txt?path=…&fich=IniciativasXVII_json.txt` | 2 367 | 2 339 | 0 | 142 | full_name 0, parliamentary_name 142 | 0 | 19 973 | 16 885 |
| XVI | `…/doc.xml?path=…&fich=IniciativasXVI.xml` | 1 548 | 1 436 | 0 | 490 | full_name 4, parliamentary_name 486 | 0 | 10 058 | 12 874 |

XVI is the live proof of the XML carrier end-to-end: same five-value vocabulary, same block-label
warnings (`a favor`, `ausencia` — open item 1, since CLOSED by `vote-vocabulary-detalhe`, applied
identically to both carriers), `ballot_roll_call 0`
(no invented ballots), divergers through the same two-key resolution. One legislature per run (AD-12).
The XVII roll-call count moved 2 337 → 2 339 between the 2026-11-23 and 2026-11-24 fetches — the
export itself changed, not the parser.

**Carrier source change, measured 2026-11-24:** the AR now publishes the *current* XVII Iniciativas
export as an XML document too — the folder lists an `IniciativasXVII.xml` anchor next to the
`IniciativasXVII_json.txt` one (the JSON link still serves JSON; the wire — field spellings,
`detalhe` shape, diverger blocks — is the same in both). `parse::sniff` decides the mapper from the
body, never the file name (FR-9), so either carrier can serve any run; live equivalence was proven
by running XVII through both links back-to-back: identical 2 367 rows, identical roll-call/party-block
counts, and identical diverger telemetry (139 + 3 unknown_deputy while the deputies table held the
XVI-era short-name spelling; 142/142 after the current roster republished). One consequence recorded:
`deputies.short_name_norm` is one row per person, so a historical backfill republishes historical
spellings — the current-legislature cadence (deputados before iniciativas in the same run) keeps the
current spelling authoritative; a bare `--dataset iniciativas` run right after a backfill of another
legislature can resolve a few names by the historical spelling (measured 3 of 142, skipped loudly,
never guessed — A4.1 1a's escalation note applies to any per-legislature identity work).

**SUPERSEDED by t6b / migration `0061` (tech-lead ruling A6).** The run-order note above is the
measurement record of a storage defect, not a standing rule: `deputies.short_name_norm` held ONE
spelling per person, so any permutation of a historical replace and a current initiatives-only run
could move the current resolution numbers (the 3-of-142 drift). A6 ruling 1 moved the published
parliamentary name to `deputy_parliamentary_names (deputy_id, legislature_id)`, so each roster
restates its own spellings and A6 R4.3's "current cadence must run last" rule is retired. The
measurement stays here; the resolution is the section below.

## t6b per-legislature names — order-independence proof (runs 2026-11-24, seeded snapshot copies, `tests/golden/POLICY.md` R2; read from `ingestion_freshness.row_count_detail`, never hand-written)

Coverage restated **per legislature**, which is what the new key makes honest (the person-level line
above — "263 of 271 XVII deputies" — counted one shared column; these count each roster's own rows):

| Legislature | name rows for that roster | divergers printed | resolved_by | divergence_skipped |
|---|---|---|---|---|
| XVII (current) | 263 of 271 seated | 142 | full_name 0, parliamentary_name 142 | 0 |
| XVI | 274 | 490 | full_name 4, parliamentary_name 486 | 0 |
| II | 416 | 251 | full_name 8, parliamentary_name 243 | 299 (`malformed_item`, unchanged) |

II is the proof that the ruling was worth making: under 0052 a II backfill resolved **0** printed
names (251 `unknown_deputy` skips), because the column held a XVII- or XVI-era spelling no II roster
ever published. With its own roster's spellings it resolves 251 of 251. A6 R4.4 allows historical
numbers to improve; nothing regressed (XVI holds its 486 + 4 exactly).

**The A6 R4.4 gate itself** — every permutation of {current XVII run, one historical backfill run,
bare `--dataset iniciativas` re-run} on a snapshot copy of the live data, with **no restoring
`deputados` run** before the measurement:

| Permutation | XVII `resolved_by` | XVII `unknown_deputy` |
|---|---|---|
| XVI backfill → current run → XVI backfill → `--dataset iniciativas` | parliamentary_name 142 | 0 |
| II backfill → current run → XVI backfill → bare `--dataset iniciativas` | parliamentary_name 142 | 0 |
| II backfill → `--dataset iniciativas` | parliamentary_name 142 | 0 |
| current run twice (idempotency, t6 AC4 extended to names) | parliamentary_name 142 | 0 |

The 139 + 3 regression is unmeasurable now, and zero rows satisfy `short_name_norm = name_norm` (the
A4.1 1b equality rule as A6 R2.4's no-row rule).

**Post-migration gap, documented and not patched (A6 R2.3, AC6):** `0061` copies no data, because a
surviving per-person value cannot state which legislature published it. On a database migrated
before its next `deputados` replace, a bare `--dataset iniciativas` run resolves **0 of 142**
(measured on a snapshot copy: `resolved_by full_name 0, parliamentary_name 0`,
`skip_reasons.unknown_deputy 142`, exit 0, every skip printed loudly) — full-name key only, never a
guess. One `deputados` replace closes it, and any full run does it in FR-14 order.

## Consequences for v0 (all contract-conformant, no fake data)

| Surface | Behaviour today | Why |
|---|---|---|
| `GET /api/v1/iniciativas/{id}/votos` | `200 []` where the AR printed nobody; real named rows where the `detalhe` names divergers (e.g. iniciativa `315160`, two roll calls both printing Rui Rocha — one row per roll call, correct) | the recorded deputy-level data is served |
| `GET /api/v1/deputados/{id}/votos` | real rows in the deputy's history for recorded divergers | same |
| `GET /api/v1/iniciativas/{id}` → `votes_summary` | `null` for every XVII initiative: the §5.7 tally is computed only over `vote_source='roll_call'` ballots (A4 §6, enforced by t4b), and the measured count of those is 0 — outcome stays visible through `estado`/`events`, the printed individuals through §5.8 | a tally from 3 names reads like a plenary result |
| `votacao` | populated (2 337 rows for XVII) | roll calls are stated |
| `party_block_votes` | populated (19 957 rows after the D1 re-ingest, all four states named — 0 `other`; 123 with `member_count`) | group tallies are stated verbatim |
| `voto` | 142 rows, all `vote_source='recorded_divergence'`, all with `provenance` and `name_key` | only printed individuals (A4/A4.1) |

## Parser posture (t5, and mandatory for t6)

1. `voto` rows are written **only** from payload fields that state a deputy's ballot: full nominal
   lists under `DetalheVotacao` (generic path kept per A4.1 ruling 2 — fixture-tested, measured 0
   occurrences live), and named divergers via `parse_json/vote/divergers`, each row with mandatory
   `provenance` and `name_key`.
2. A partial ballot list is published as stated; entries with no cad id are dropped and counted —
   never completed from the party bloc.
3. Party blocks map **only** to `party_block_votes`, never into `voto`, never into `votes_summary`;
   `votes_summary` is published only for roll calls whose ballots are all `vote_source='roll_call'`
   (A4 §6/t4b — enforced by t4b, not by ingestion).
4. `detalhe`'s HTML is not copied into any column: the raw body is the archive (FR-8).
5. A roll call with no date of its own is dated from its parent event; never `NULL` (`vote_date`
   is NOT NULL), and never guessed otherwise.
6. Every skipped printed item is counted under an A4/A4.1 reason code (`conflicting_name_key`
   included) with one example fragment in the CLI run summary (AC11); a malformed `detalhe` is a
   warning, never an error.
7. Identity resolution is two-key, unique-or-skip (A4.1 1c): official name first; parliamentary name
   only on a miss, only when unique and the printed acronym positively agrees; keys pointing at
   different people are skipped, both ids logged. No fuzzy matching anywhere.

## Open items for tech-lead / t6

1. **FR-6 table vs block labels — CLOSED (vote-vocabulary-detalhe, tech-lead call from the Phase 6
   verdict, 2026-11-26).** `domain::vote::from_raw` used to map only the *ballot* vocabulary
   (`favoravel`, `contra`, `abst*`, `ausente`, `faltou`, `nao votou`), so the `detalhe` line labels
   `A Favor` and `Ausência` landed as `vote='other'` with the published label in `raw_vote` — 62.5 %
   of all ballots. The table now covers the whole published line-label family
   (`A Favor` → favorable, `Ausência` → absent; `Contra` and `Abstenção` already mapped); still ONE
   table, still in `domain/vote.rs`, unmapped values still `other` + verbatim `raw_vote` (A4).
   Measured on the live database, after re-ingesting all 16 ingested legislatures one at a time
   (`ingest --legislatura <n> --dataset iniciativas --force`; the raw cache made every re-run
   zero-network, AD-6/NFR-9):

   | Table | Before | After |
   |---|---|---|
   | `ballots` (27 505 total, unchanged) | other 17 196 (`A Favor` 13 078 + `Ausência` 4 118), against 6 610, abstention 3 699 | **other 0**, favorable 13 078, absent 4 118, against 6 610, abstention 3 699 |
   | `party_block_votes` | 207 300 rows: other 132 004 (`A Favor` 129 678 + `Ausência` 2 326), against 41 071, abstention 27 574, absent 6 651 | 204 974 rows: **other 0**, favorable 129 678, against 41 071, abstention 27 574, absent 6 651 |

   The 2 326-row block drop is a merge, not a loss: an `Ausência:` line names a group the AR also
   lists in `ausencias`, and both now normalize to the same `(roll_call_id, party_acronym, 'absent')`
   key (0 of those 2 326 labels printed a `member_count`, so no published count was overwritten).
   Ballot totals and the `raw_vote ⟺ other` CHECK hold on every row (0 violations), and FR-28
   re-ran `quality_check --all --force` after the re-ingest: **16/16 `pass`, exit 0** — the
   crosscheck had already mapped these labels, so agreement held exactly as predicted.
   Not re-captured: the frozen golden seed (`tests/golden/seed/golden_seed.sql.gz`) keeps its
   pre-fix `'other'`/`A Favor` rows by design (POLICY R2 — a baseline move is a tech-lead event);
   the golden gates replay their own snapshot and stay byte-identical.
2. **Per-deputy page URLs — CLOSED (deputy-source-url).** Neither `InformacaoBase` nor
   `RegistoBiografico` publishes a per-person URL, so `deputies.source_url` stays stated-only
   (NULL today); FR-7's no-construction rule narrows to token-bearing download URLs, and §5.4's
   `source_url` is derived at the endpoint layer from the cad id (`api::deputies::biography_url`).
3. **`legislatura.id` is the roman label** (`XVII`) — the only identifier present in every file
   family. `DataInicioleg` is the legislature start; `DataFimleg` is a **session** boundary and is
   NOT written as `legislatura.end_date`.
4. **Diverger identity (A4.1 — CLOSED with measurements; A6 — CLOSED with a schema change).** Printed
 names are parliamentary short
   names; the second key resolves 142/142 (see the A4.1 census section above). If a historical
   legislature shows `DepNomeParlamentar` varying per legislature for one person, t6 escalates
   rather than widening the key (A4.1 ruling 1a note). **It did, t6 escalated, and A6 landed the
   per-legislature table; see the t6b section.**
5. **t6** inherits: the two-key index and acronym-agreement guard, the dataset order (deputados
   before iniciativas per legislature), per-legislature divergence censuses and `resolved_by`
   reporting; DAR narrative parsing stays out of scope (backlog).
