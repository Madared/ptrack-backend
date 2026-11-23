# PTrack backend — binding style & architecture (tech-lead authored)

Style: Idiomatic
Architecture: Modular Monolith

Author: tech-lead. Date: 2026-11-23 (rev 5: English-only identifiers, product-owner clarification
of rev 4; rev 4: language directive; rev 3: A1 boot, A2 module dirs, A3 vote granularity).
Scope: `/workspace/PTrack/ptrack-backend` — this file is law for every `task/<slug>` branch; any
deviation is a defect returned to the author.
Sources of truth: `../../docs/SPEC.md` (Rev 2), `../../docs/API_CONTRACT.md` (Rev 2),
`../../docs/REPO_READINESS.md` §1, `../../docs/specs/backend-v0/spec.md` + `AMENDMENTS.md`.

## Rationale

**Style — Idiomatic.** The stack is fixed (AD-1: axum 0.8 + sqlx 0.8 + tokio, edition 2024). Rust has
no classes, so an OOP style would be an emulation and a pure-FP style would push combinator chains
past readability for CRUD-shaped parliamentary data. Idiomatic Rust — enums as sum types, ownership
over sharing, `Result` + `?`, traits only at real seams, `serde`/`sqlx` derives for boilerplate — is
what axum and sqlx are themselves written for, so conformance is nearly free and reviewers have an
objective bar.

**Architecture — Modular Monolith.** The repo ships exactly two deployables from one crate (API
server, ingestion binary — AD-4) over one Postgres (SPEC §5), with no microservice budget. Top-level
modules are the bounded contexts — `domain`, `db`, `api`, `ingestion`, `crosscheck` — each exposing
only its `pub` surface; transports (`main.rs`, `src/bin/*`) sit above them. This keeps the schema
backend-internal (FR-10, AD-3) behind `db/` and makes "never in the request path" (AD-4) a
dependency rule rather than a habit. Vertical Slices rejected (shared read model duplicated per
endpoint); Clean/Hexagonal rejected (port traits with one adapter each buy nothing here).

## Style rules (Rust, edition 2024)

- No class emulation: no trait objects for one implementation, no `dyn Trait` where a concrete type
  or an enum works.
- Model variants as enums (`VoteKind`, `Dataset`, `Source`, `Format`), never `(flag, payload)` pairs
  or stringly-typed structs. Unknown upstream values map to an explicit `Other`/`Unknown` variant
  that keeps the raw string — never panic, never drop.
- Errors: `Result<T, E>` wherever I/O happens; one hand-written error enum per module
  (`api::ApiError`, `ingestion::IngestError`, `db::DbError`). `?` for propagation.
  **No `unwrap()`/`expect()` outside `#[cfg(test)]` and the transport boot lines.** The boot
  carve-out is narrow (A1): in `src/main.rs`/`src/bin/*`, `expect` is allowed only for an
  unparseable `DATABASE_URL`, `TcpListener::bind`, and `axum::serve` — never for a database or
  migration failure: the server starts with Postgres down and serves 503 (FR-14, NFR-10). A CLI may
  exit non-zero on bounded-retry exhaustion; it may not panic.
- Shared state: no `Arc<Mutex<_>>`/`RwLock` (the pool is `Clone`). Single exception:
  `state::SchemaState`, an `Arc<AtomicBool>` written by `db::migration_task`, read by `api::gate`
  (A1).
- Ownership idioms: take `&str`/`&[T]`, return owned values; `&mut Tx` for transactions, not cloned
  pools.
- Data modelling: `#[derive(sqlx::FromRow)]` row structs live in `db/`; wire DTOs live in the module
  owning the transport (`#[serde(rename_all = "snake_case")]`, explicit `Option<T>`). AR-facing DTOs
  use container-level `#[serde(rename_all = "PascalCase"|"camelCase")]` + `#[serde(alias)]` only for
  genuine exceptions + `#[serde(default)]` on every optional; **never** `deny_unknown_fields`.
  Domain structs are plain Rust — no serde/sqlx attributes in `domain/`.
- Async: `async fn` only at I/O boundaries; no blocking calls in async code; every network call has a
  timeout; never hold a transaction across a network fetch; background work is a spawned task with
  backoff and rate-limited logging, never a blocking boot step.
- **Size limits: files < 200 lines, functions < 30 lines — never waived for payload size; a big
  format becomes a module directory (A2).** Pre-approved conversions:
  `src/ingestion/parse_json/*`, `src/ingestion/parse_xml/*`, `src/db/write/*`, plus one nested split
  per oversized dataset DTO (note it in the commit body). Anything else: escalate to tech-lead
  instead of creating a directory.
- SQL: in `src/db/**` only, as `&str` consts or inline `sqlx::query*` with `$n` bindings, never
  `format!` of user input. **No `sqlx::query!`/`query_as!` compile-time macros** (they need a live
  migrated `DATABASE_URL` at build time and would break hermetic builds, NFR-13); use
  `sqlx::query_as::<_, Row>(SQL)` + `FromRow`.
- **Naming and language: see “Language of code” — English-only identifiers.** `snake_case`
  modules/functions, `PascalCase` types, contract fields English snake_case (AD-8).
- Unicameral rule (NFR-7): no `chamber`, `house`, `senate`, `upper`/`lower` identifiers, columns or
  fields anywhere — schema, code, or payload.
- **Official-record authenticity (A3/A4, NFR-3):** a row is written only if the AR source states it.
  Group tallies go to `party_block_votes`; `ballots` (one row = one deputy's recorded vote,
  currently table `voto`) is never derived, split, extrapolated, or filled in from aggregates.
- Docs: `///` rustdoc on every `pub` item — one-line English summary starting with the item name;
  module `//!` header states responsibility and owning item. Decisions that look like omissions (the
  gate answering 503 before routing; `votes_summary` being null) must be justified in rustdoc.
- Tests: `#[cfg(test)] mod tests` beside the code for pure logic; HTTP tests in `tests/` via
  `tower::ServiceExt::oneshot` against `AppState::test_state()` (lazy pool, hardcoded unreachable
  DSN, **no env mutation**). Test names English
  (`list_mandates_filter_by_party_and_query`, not `lista_deputados_com_filtro`).
- Lints: no `#[allow]` except `dead_code` on stub files created ahead of use (each names the item
  that removes it).

## Language of code (product-owner directive rev 2 + clarification, 2026-11-23 — binding, rev 5)

**PTrack is pt-PT for its users; all code is English.**

**English is mandatory for every identifier**: types, traits, enum variants, functions, methods,
variables, constants, parameters, struct fields, module names, file names, test names, CLI flags,
env-var names, log field names, **and SQL identifiers (tables, columns, indexes, constraints)** for
anything created now. English is also mandatory for comments, doc-comments, commit messages, branch
names, internal documentation, and every log/error message that is not user-visible.

**Portuguese is permitted in exactly two categories:**

1. **User-visible strings** — app-facing copy and i18n registry resources (AD-10). In this repo the
   user-visible strings are contract-facing: the FR-3 `error.message` and `details[].message`
   (consumers render them verbatim, FR-25), and the API's **values**.
2. **Official-record data VALUES as served and stored** — `"Em votação"`, `"Projeto de Lei"`,
   deputy names and initiative titles, the AR's raw vote strings (`«Abstencão»`), source HTML
   (`detalhe`) as received, and the contract's dataset labels (`"iniciativas"`) and **URL path
   literals** (`/api/v1/deputados`, `/iniciativas/{id}/votos`), which are published API surface, not
   identifiers (AD-8, NFR-11: never translated).

Anything else — an identifier shaped like a Portuguese word — is a defect.

**How the two sides coexist (the pattern every module follows):**

```rust
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RawRollCall {                       // English type
    #[serde(rename = "descricao", alias = "Descricao")]
    pub description: Option<String>,           // English field, PT literal value
    #[serde(rename = "unanime", alias = "Unanime")]
    pub unanimous: Option<bool>,
}
pub enum VoteKind { Favorable, Against, Abstention, Absent, Other }   // English variants
```

**Merged Portuguese identifiers — one rule: rename-never-bundled.**

- Renaming merged artifacts (t1–t3 on `main`: `domain/{deputado,iniciativa,legislatura,partido}.rs`
  + `Deputado`/`DeputadoMandate`/`Legislatura`/`Partido`, `db/read/{deputados,iniciativas}.rs`,
  `api/{deputados,iniciativas}.rs`, `tests/api_*.rs`, and the tables `legislatura`, `partido`,
  `deputado`, `mandato`, `iniciativa`, `iniciativa_event`, `votacao`, `voto`) happens **only in the
  dedicated sweep item `t1b-english-naming`**, whose rename map is normative
  (`../../docs/specs/backend-v0/t1b-english-naming.md`).
- **Touching one of those files for feature work never triggers a rename in that diff.** A diff that
  bundles renames with feature work is refused (it destroys reviewability and, for tables, would put
  an unreviewed schema rename inside someone else's item).
- Every identifier a diff **introduces** — new file, new type, new function, new field, new column,
  new test name — is English, including inside a merged file it is editing.
- Until `t1b` lands, referencing the legacy names is correct and expected (`Initiative` is a merged
  name; `initiative_rows` is yours and must be English). After `t1b` lands, the legacy names do not
  exist and any new code using them is a defect.

**In-flight, unmerged code is new code** — `task/t5-ingestion-current` must rename its own
Portuguese identifiers to English **before merge** (its files, types, fields and new SQL names; map
in t1b §"In-flight rename map"). It does not rename anything belonging to `main`.

**SQL identifiers.** Column names are already English (`id`, `name_norm`, `vote_date`,
`party_acronym`, `member_count`, `vote_source`, `provenance`, `row_count_detail`). Table names are
the legacy Portuguese residue of t1 and are handled by `t1b` as a single `ALTER TABLE … RENAME`
migration (data-preserving, no re-ingest). **New** SQL identifiers created by t5/t6/t8 are English
and must not extend the legacy set: A3/A4's `votacao_partido` is created as **`party_block_votes`**,
its columns/indexes likewise English (`party_block_votes_roll_call_id_idx`). Where an older
amendment or item spec still prints `votacao_partido`, `vote_source`-era DDL text, or a
`votacao`/`voto` table name in a **new** object's name, this section overrides it.

Derived review rules:

- Portuguese identifier in new code (any kind, including SQL) ⇒ **refuse the merge**, return to
  author (INV-4).
- Retroactive rename churn outside `t1b` ⇒ **refuse the merge**.
- Route paths, contract field names, `Dataset::as_str()`/`Source::as_str()` labels ⇒ unchanged
  (contract-visible data, API_CONTRACT §1/§5.9, AD-8).
- AR source keys (`#[serde(rename = "…")]`, XML element names, `fich=` file names, `DA*.aspx` paths)
  ⇒ literal values, verbatim; the holding identifier is English.
- Conventional Commits in English (`feat(ingestion): …`, `refactor(naming): …`); branches stay
  `task/<item-id>` with English slugs.

## Folder structure

```
ptrack-backend/
├── .pi/STYLE.md                 # this file (tracked; tech-lead edits only)
├── migrations/                  # sqlx text migrations, embedded by sqlx::migrate! (FR-10)
│   ├── 0001_schema.sql          # t1: tables (legacy PT names until t1b) — merged
│   ├── 0002_indexes.sql         # t1: search/filter indexes — merged
│   ├── 0050_vote_granularity.sql# t5 (A3): roll-call outcome cols + party_block_votes   [0050–0099]
│   ├── 0051_recorded_divergences.sql # t5 (A4): ballots.vote_source/provenance, freshness detail
│   ├── 0060_english_naming.sql  # t1b: table + column RENAME sweep (reserved 0060)
│   ├── 0061+…                   # t6 ingestion addenda          (0061–0099)
│   └── 0100+…                   # t8 data_quality_check         (0100+ reserved)
├── src/
│   ├── main.rs                  # SERVE transport: pool → spawn migration task → bind (A1) — t2
│   ├── lib.rs                   # `pub mod` list ONLY (append one line, never reformat)
│   ├── state.rs                 # AppState { pool, schema: SchemaState } + test_state() (A1) — t2
│   ├── domain/                  # bounded context: AR domain model, zero I/O
│   │   ├── mod.rs  norm.rs      # norm.rs: accent/case normalization (?q=, FR-29/30)
│   │   ├── vote.rs              # VoteKind + raw→normalized mapping (FR-6)
│   │   ├── deputy.rs  initiative.rs  legislature.rs  party.rs        # post-t1b (currently
│   │   │                deputado.rs / iniciativa.rs / legislatura.rs / partido.rs on main)
│   ├── db/                      # bounded context: the ONLY module that speaks SQL
│   │   ├── mod.rs  pool.rs      # create_pool, run_migrations, migration_task (A1) — t2
│   │   ├── freshness.rs  raw_cache.rs        # FR-31 / FR-8 — t5
│   │   ├── write/               # A2 layout (t5): upserts + tx helpers
│   │   │   ├── mod.rs  reference.rs  deputies.rs  initiatives.rs  votes.rs   # post-t1b
│   │   ├── ingest.rs            # t5 row shapes: InitiativeRows/DeputiesRows/PartyVoteRow …
│   │   └── read/
│   │       ├── mod.rs  reference.rs  deputies.rs  initiatives.rs  votes.rs    # post-t1b
│   ├── api/                     # bounded context: HTTP serving path — t2 owns mod.rs
│   │   ├── mod.rs  envelope.rs  error.rs  pagination.rs  gate.rs  cors.rs  meta.rs
│   │   ├── reference.rs         # /legislaturas /partidos (t3)
│   │   ├── deputies.rs  initiatives.rs       # post-t1b (api/{deputados,iniciativas}.rs on main)
│   ├── ingestion/               # bounded context: AR portal (never in request path, AD-4)
│   │   ├── mod.rs  config.rs  discovery.rs  fetch.rs  cache.rs  parse.rs
│   │   ├── deputy_index.rs       # A4: DeputyIndex (built by one db/ query, parser stays pure)
│   │   ├── dataset_current.rs  dataset_backfill.rs        # FR-31 phases (t5, t6)
│   │   ├── ATTRIBUTION.md  LICENSE.md                   # FR-27 (t7) — stay next to the code
│   │   ├── parse_json/          # A2: current-legislature JSON exports
│   │   │   ├── mod.rs
│   │   │   ├── initiatives/  deputy/            # post-A4 in-flight rename (iniciativas/, deputado/)
│   │   │   └── vote/{mod.rs,blocks.rs,divergers.rs}          # divergers.rs = A4 (English)
│   │   ├── parse_xml/           # A2: historical XML/XSD + DAR (t6)
│   │   │   └── mod.rs  gazette.rs  initiative.rs             # dar.rs → gazette.rs (t1b rule: new
│   │   │                                                      # t6 files are English from the start)
│   ├── crosscheck/              # FR-28 verification (t8): mod.rs  sources.rs  compare.rs
│   └── bin/{ingest.rs, quality_check.rs}
├── tests/
│   ├── api_contract.rs          # t2
│   ├── api_deputies.rs  api_initiatives.rs  domain_norm.rs       # post-t1b (api_deputados.rs,
│   │                                                            # api_iniciativas.rs on main)
└── docs/
    ├── privacy/art30-processing-record.md      # NFR-4 (t7)
    └── notes/vote-source-gap.md                # A3/A4 completeness report (t5, t6)
```

`src/router.rs` (scaffold) was replaced by `src/api/mod.rs` in t2; `src/db.rs` by `src/db/pool.rs`
in t1. `src/ingestion/fixtures/*` hold trimmed upstream samples (values verbatim, no tokens).
Files annotated *post-t1b* are the sweep's target state; until `t1b` merges, the legacy names in
parens are what is on `main` and are **not** touched by other items.

## Dependency rules

- `domain/` → nothing in this crate, std (+`chrono` types) only. Shared kernel.
- `db/` → `domain/`, `state/`. Nothing else. `sqlx` and SQL strings appear nowhere else (`db::
  migration_task` is the only migrator caller; `DeputyIndex` is built here and passed **out**).
- `api/` → `db/`, `domain/`, `state/`. Never builds SQL, never names a table (so
  `party_block_votes` is invisible to it, A3/A4), never imports `ingestion/` or `crosscheck/`.
- `ingestion/` → `db/`, `domain/`, `state/`. Never imports `api/`, never starts a listener; no
  handler calls it (AD-4).
- `crosscheck/` → `db/`, `domain/`. Read-mostly; writes only `data_quality_check`. Not imported by
  `api/`.
- `src/bin/*` and `src/main.rs` are composition roots: any import, no business logic (≤ ~40 lines).
- A module never reaches into a sibling's private internals; use only the `pub` surface declared in
  its `mod.rs`. New cross-module needs are spec'd by tech-lead, not `pub(crate)`-widened.
- Every new file lands in the tree above, under an **English** name (Language of code); a new
  directory requires a tech-lead ruling (A2 lists the pre-approved ones). No `utils/`, no
  `helpers/`. `src/lib.rs`, `src/db/mod.rs`, `src/db/read/mod.rs`, `src/ingestion/mod.rs` module
  lists are append-only lines.
- **Migrations are append-only and numbered:** `0001`–`0049` schema (t1), `0050`–`0059` t5,
  `0060` `t1b` naming sweep, `0061`–`0099` t6, `0100`+ t8. Take the next free number after rebasing;
  never edit or renumber a merged migration — which is why renames are a new migration, not an edit.
- `Cargo.toml` has one owner at a time: t1 → t9 → t2 → t3 → t4 → t5 → **t1b** → t6 → t8. `tokio`
  stays `["rt-multi-thread","macros","net","time"]`; no widening without a ruling.

## Audit checklist

- [ ] **Language of code: every identifier the diff introduces is English — types, functions, fields,
      variables, constants, modules, files, tests, CLI flags, env names, SQL tables/columns/indexes;
      Portuguese appears only in user-visible strings (`error.message`, `details[].message`, i18n
      resources) and official-record VALUES (incl. contract URL path literals and dataset labels)**
- [ ] **No rename churn bundled into a feature diff: merged legacy names are touched only by `t1b`
      (rename-never-bundled)**
- [ ] code matches `Style: Idiomatic` (no trait-object class emulation, no `unwrap`/`panic` on a
      request path)
- [ ] boot honors A1: no `expect`/`unwrap` on any DB/migration call; server starts with Postgres
      down and answers 503; only shared mutable state is `SchemaState`
- [ ] files < 200 lines, functions < 30 lines; over-limit modules became **pre-approved** directories
      (A2), not big files; `wc -l` evidence in the PR body
- [ ] `serde` discipline: container-level `rename_all`, `default` on optionals, no
      `deny_unknown_fields`; AR keys as literals/aliases only, holding identifiers English
- [ ] A3/A4: no `ballots`/`voto` row the AR did not state; group tallies only in
      `party_block_votes`; `votes_summary` published only for complete roll calls; nothing in `api/`
      reads the group table
- [ ] code matches `Architecture: Modular Monolith` — every new file lands in the declared tree
- [ ] dependency rules respected: `domain` imports nothing; `sqlx` only in `db/`; no
      `api → ingestion` edge; no sibling-private access
- [ ] migrations appended within the reserved ranges; none edited or renumbered
- [ ] no chamber/house/senate structure anywhere (NFR-7); all id fields opaque `String` (AD-6)
- [ ] no secret, token, or credential literal in any file, fixture, or log line (NFR-12)
- [ ] tests mutate no env and pass with Postgres both down and up (NFR-13)
- [ ] no abstraction smuggled in (e.g. a generic repository trait with one implementer)
- [ ] deviations carry a spec-approved exception noted in the diff — approved by tech-lead only
