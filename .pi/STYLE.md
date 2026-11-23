# PTrack backend — binding style & architecture (tech-lead authored)

Style: Idiomatic
Architecture: Modular Monolith

Author: tech-lead. Date: 2026-11-23 (rev 4: product-owner language directive — see
“Language of code”; rev 3: A1 boot carve-outs, A2 module directories, A3 vote-granularity data
rule). Scope: `/workspace/PTrack/ptrack-backend` — this file is law for every `task/<slug>` branch;
any deviation is a defect returned to the author.
Sources of truth: `../../docs/SPEC.md` (Rev 2), `../../docs/API_CONTRACT.md` (Rev 2),
`../../docs/REPO_READINESS.md` §1, `../../docs/specs/backend-v0/spec.md` + `AMENDMENTS.md`.

## Rationale

**Style — Idiomatic.** The stack is fixed (AD-1: axum 0.8 + sqlx 0.8 + tokio, edition 2024). Rust
has no classes, so an OOP style would be an emulation (trait-object hierarchies, `self` baggage)
and a pure-FP style would push iterator/adapter combinator chains past readability for CRUD-shaped
parliamentary data. Idiomatic Rust — enums as sum types, ownership over sharing, `Result` + `?` for
control flow, traits only where a real seam exists, `serde`/`sqlx` derives for boilerplate — is what
axum and sqlx themselves are written for, so conformance is nearly free and reviewers have an
objective bar.

**Architecture — Modular Monolith.** The repo ships exactly two deployables from one crate (the API
server and the ingestion binary, AD-4) over one Postgres (SPEC §5), with no microservice budget.
Top-level modules are the bounded contexts — `domain`, `db`, `api`, `ingestion`, `crosscheck` — each
exposing only its `pub` surface; transports (`main.rs`, `src/bin/*`) sit above them. This is
bounded-context-first without the ops cost of separate crates/repos, it keeps the schema
backend-internal (FR-10, AD-3) behind `db/`, and it makes "never in the request path" (AD-4) a
dependency rule rather than a habit. Vertical Slices was rejected: deputados/iniciativas/votes share
one read model and one raw cache, so per-endpoint folders would duplicate the join logic many times.
Clean/Hexagonal were rejected: port traits with a single adapter each buy nothing at this scale.

## Style rules (Rust, edition 2024)

- No class emulation: no trait objects for one implementation, no inheritance-shaped `base` structs,
  no `dyn Trait` where a concrete type or an enum works.
- Model variants as enums (`VoteKind`, `Dataset`, `Source`, `Format`), never as `(flag, payload)`
  pairs or stringly-typed structs. Unknown upstream values map to an explicit `Other`/`Unknown`
  variant that keeps the raw string — never panic, never drop.
- Errors: `Result<T, E>` wherever I/O happens; one hand-written error enum per module
  (`api::ApiError`, `ingestion::IngestError`, `db::DbError`). `?` for propagation.
  **No `unwrap()`/`expect()` outside `#[cfg(test)]` and the transport boot lines.** The boot
  carve-out is narrow (A1): in `src/main.rs`/`src/bin/*`, `expect` is allowed only for an
  unparseable `DATABASE_URL`, `TcpListener::bind`, and `axum::serve` — never for a database or
  migration failure: the server starts with Postgres down and serves 503 (FR-14, NFR-10). A CLI may
  exit non-zero on bounded-retry exhaustion; it may not panic.
- Shared state: no `Arc<Mutex<_>>`/`RwLock` anywhere (the pool is already `Clone`). The single
  permitted exception is `state::SchemaState` — an `Arc<AtomicBool>` boot-readiness flag written by
  `db::migration_task`, read by `api::gate` (A1).
- Ownership idioms: take `&str`/`&[T]`, return owned `String`/`Vec<T>`; `&mut Tx` for transactions,
  not cloned pools.
- Data modelling: `#[derive(sqlx::FromRow)]` row structs live in `db/`; wire DTOs live in the
  module owning the transport, `#[serde(rename_all = "snake_case")]` with explicit `Option<T>` for
  contract-optional fields. AR-facing DTOs (t5/t6) use container-level
  `#[serde(rename_all = "PascalCase")]` + `#[serde(alias = "…")]` only for genuine exceptions +
  `#[serde(default)]` on every optional; **never** `deny_unknown_fields` (upstream adds keys).
  Domain structs are plain Rust — no serde/sqlx attributes in `domain/`.
- Async: `async fn` only at I/O boundaries; no blocking calls in async code; every network call has
  a timeout; never hold a transaction across a network fetch; background work (the migration retry
  loop) is a spawned task with backoff and rate-limited logging, never a blocking boot step.
- **Size limits: files < 200 lines, functions < 30 lines. The limit is never waived for payload
  size — a big format becomes a module directory, not a big file (A2).** Where a module already
  exists as a file and outgrows the limit, convert it to `name/mod.rs` + topic files while keeping
  the public path (`ingestion::parse_json::…`, `db::write::…`) stable. Only these conversions are
  pre-approved: `src/ingestion/parse_json/*`, `src/ingestion/parse_xml/*`, `src/db/write/*`, and one
  further split inside a dataset DTO file if it still exceeds the limit. Anything else: escalate to
  tech-lead instead of creating a directory.
- A handler over 30 lines is split: parse → query → transform (DTO `From`/`TryFrom`) → respond.
- SQL: in `src/db/**` only, as `&str` consts or inline `sqlx::query*` with `$n` bindings, never
  `format!` interpolation of user input. Runtime-bound queries only — **no `sqlx::query!`/`query_as!`
  compile-time macros** (they need a live migrated `DATABASE_URL` at build time and would break
  hermetic `cargo build`/`cargo test`, NFR-13). Use `sqlx::query_as::<_, Row>(SQL)` + `FromRow`.
- Naming: `snake_case` modules/functions, `PascalCase` types, contract fields in English snake_case
  (AD-8). **Language: everything in code is English — see “Language of code”; the only Portuguese
  permitted is in the three categories it lists (user-facing strings, `error.message`, official-record
  values) plus the closed schema/route vocabulary and the grandfathered file names.**
- Unicameral rule (NFR-7): no `chamber`, `house`, `senate`, `upper`/`lower` identifiers, columns or
  fields anywhere — schema, code, or payload.
- **Official-record authenticity (A3, NFR-3):** a row is written only if the AR source states it.
  Party-level block votes go to `votacao_partido`; `voto` (one row = one deputy's stated ballot) is
  never derived, split, extrapolated, or filled in from aggregates.
- Docs: `///` rustdoc on every `pub` item — one-line summary starting with the item name, then
  detail; module `//!` header states responsibility and owning item. **Written in English**
  (Language of code). Decisions that look like omissions (the gate answering 503 before routing;
  `voto` staying empty) must be justified in rustdoc.
- Tests: `#[cfg(test)] mod tests` beside the code for pure logic; HTTP tests in `tests/` via
  `tower::ServiceExt::oneshot` against `AppState::test_state()` (lazy pool, hardcoded unreachable
  DSN, **no env mutation** so the suite stays parallel-safe and green without Postgres). Test names
  in English (`list_mandates_filters_by_party_and_query`).
- Lints: no `#[allow]` except `dead_code` on stub files created ahead of use (each names the item
  that removes it).

## Language of code (product-owner directive, 2026-11-23 — binding, rev 4)

PTrack targets the pt-PT market for **users**; all **code** is English.

English is required for: identifiers of every kind (variables, functions, types, traits, enum
variants, modules, file names, test names, CLI flag names, env-var names, log field names), all
comments and doc-comments, commit messages, branch names, and internal documentation (`README.md`,
`docs/**`, rustdoc, this file, the specs). Any error or log message that is **not** user-visible is
English — that includes every `IngestError`/`DbError` display string, all CLI output, `tracing`/
`log` lines, test assertion messages, and panics.

**Portuguese is permitted only in these places:**

1. **User-visible strings** — app-facing copy and the i18n registry resources (AD-10). In this repo
   the only user-visible strings are the contract-facing ones below.
2. **`error.message` (FR-3, API_CONTRACT §3)** — user-facing by contract (FR-25 says consumers may
   render it verbatim), so it stays Portuguese. `error.code` stays English (it is an enum, not copy),
   `details[].message` is user-visible too ⇒ Portuguese.
3. **Official-record domain values sourced from the AR** — `estado`/`tipo` labels, `descricao`,
   titles, names, raw vote strings, dataset/acronym values (AD-8, NFR-11: never translated).

Plus two bounded mechanical exceptions, which exist so this directive causes **no retroactive churn**:

- **Closed schema + route vocabulary** (names the AR entities whose published names are the product
  surface): table/column identifiers `legislatura`, `partido`, `deputado`, `mandato`, `iniciativa`,
  `iniciativa_event`, `votacao`, `votacao_partido`, `voto` (and their columns: `resultado`→ already
  `result`, `unanime`, `reuniao`→ stored as `meeting`, `tipoReuniao`→ stored as `meeting_type`,
  `publicacao`→ stored as `publication`), and the contract path literals
  `/api/v1/{legislaturas,partidos,deputados,iniciativas,meta}` with `/iniciativas/{id}/votos`,
  `/deputados/{id}/votos`. This list is **closed**: a new table, column, path, or SQL alias outside
  it is English (`raw_fetch`, `ingestion_freshness`, `data_quality_check`,
  `schema_ready` show the pattern). Anything not on the list ⇒ English.
- **Grandfathered Rust file names** (merged or in flight, renamed only with a tech-lead ruling —
  churn is explicitly forbidden): `src/api/{deputados,iniciativas}.rs`,
  `src/db/read/{deputados,iniciativas,votes}.rs`, `src/domain/{deputado,iniciativa,legislatura,partido}.rs`,
  `src/ingestion/parse_json/{deputado,iniciativas}/`, `tests/api_{deputados,iniciativas}.rs`. The
  grandfather set is fixed: **new** Rust files and modules take English names (`reference.rs`,
  `votes.rs`, `blocks.rs`, `party_blocks.rs`, `dataset_backfill.rs`), and if a new file belongs
  beside a grandfathered one, name it in English — do not copy the Portuguese pattern.

Derived rules for review:

- A Portuguese identifier, comment, doc-comment, test name, log/error string (non-user-facing),
  commit message, branch name, or filename in **new** code is a review-blocking defect: refuse the
  merge and return it to the author (INV-4). Already-merged code is **not** re-opened; there is no
  retroactive rename sweep, and a task that bundles such churn with feature work is itself a defect.
- Route paths, contract field names, and `Dataset::as_str()` / `Source::as_str()` labels are
  contract-visible data ⇒ unchanged (API_CONTRACT §1, AD-8; §5.9 dataset names).
- AR source keys (`#[serde(alias = "NomeCompleto")]`, `#[serde(rename = "…")]`, XML element names,
  `fich=` file names, `DA*.aspx` page paths, `"Em votação"`, `«Abstencão»`) are literals inside
  English code ⇒ exactly as published, never translated — but the **struct/field holding them** is
  English (`pub struct DeputiesRecord { pub full_name: String }`).
- `domain::vote::from_raw` and `domain::norm` keep their matching tables keyed by Portuguese
  **literal values** with English variants (`VoteKind::Abstention` ⇐ `"abst"`) — that is the shape
  every module follows.
- Branch names stay `task/<item-id>` (English slugs); commit messages follow Conventional Commits in
  English (`feat(api): …`, `fix(ingestion): …`).

## Folder structure

```
ptrack-backend/
├── .pi/STYLE.md                 # this file (tracked; tech-lead edits only)
├── migrations/                  # sqlx text migrations, embedded by sqlx::migrate! (FR-10)
│   ├── 0001_schema.sql          # t1: reference + domain tables, raw cache, freshness
│   ├── 0002_indexes.sql         # t1: search/filter indexes
│   ├── 0050_vote_granularity.sql# t5 (A3): votacao outcome cols + votacao_partido
│   ├── 0051+…                   # t6 ingestion addenda          (0050–0099 reserved)
│   └── 0100+…                   # t8 data_quality_check         (0100+ reserved)
├── src/
│   ├── main.rs                  # SERVE transport: pool → spawn migration task → bind (A1) — t2-owned
│   ├── lib.rs                   # `pub mod` list ONLY (append one line, never reformat)
│   ├── state.rs                 # AppState { pool, schema: SchemaState } + test_state() (A1) — t2-owned
│   ├── domain/                  # bounded context: AR domain model, zero I/O
│   │   ├── mod.rs
│   │   ├── vote.rs              # VoteKind + raw→normalized mapping (FR-6)
│   │   ├── deputado.rs  iniciativa.rs  legislatura.rs  partido.rs   # grandfathered names
│   │   └── norm.rs              # accent/case normalization for ?q= (FR-29/FR-30)
│   ├── db/                      # bounded context: the ONLY module that speaks SQL
│   │   ├── mod.rs               # module list (t1 declares all; later items fill files)
│   │   ├── pool.rs              # create_pool, run_migrations, migration_task (A1) — t2-owned
│   │   ├── freshness.rs         # ingestion_freshness upsert/read (FR-31) — t5
│   │   ├── raw_cache.rs         # raw_fetch write/read (FR-8) — t5
│   │   ├── write/               # A2: idempotent upserts + tx helpers (FR-14)
│   │   │   ├── mod.rs  reference.rs  deputados.rs  iniciativas.rs  votes.rs
│   │   └── read/
│   │       ├── mod.rs
│   │       ├── reference.rs     # legislaturas, partidos, filter catalogs (t3)
│   │       ├── deputados.rs     # list/detail/mandates (t3) — grandfathered name
│   │       ├── iniciativas.rs   # list/detail/events/catalogs (t4) — grandfathered name
│   │       └── votes.rs         # by_deputado (t3), by_iniciativa (t4)
│   ├── api/                     # bounded context: HTTP serving path (contract producer) — t2 owns mod.rs
│   │   ├── mod.rs               # api_router()/root_router(), /api/v1 nest + gate mount (t2)
│   │   ├── envelope.rs          # {data, meta} + meta.attribution (FR-2)
│   │   ├── error.rs             # ApiError -> {error:{code,message,details?}} (FR-3, messages pt-PT)
│   │   ├── pagination.rs        # PageParams parse+validate (FR-4)
│   │   ├── gate.rs              # schema-readiness gate → 503 until migrated (A1)
│   │   ├── cors.rs              # GET-only CORS for the frontend dev origin
│   │   ├── meta.rs              # GET /api/v1/meta (FR-5, §5.9)
│   │   ├── reference.rs         # /legislaturas /partidos (t3)
│   │   ├── deputados.rs         # /deputados, /{id}, /{id}/votos (t3) — grandfathered name
│   │   └── iniciativas.rs       # /iniciativas, /{id}, /{id}/votos (t4) — grandfathered name
│   ├── ingestion/               # bounded context: AR portal (never in request path, AD-4)
│   │   ├── mod.rs  config.rs    # env-only config (NFR-12), Dataset/Source/IngestError
│   │   ├── ATTRIBUTION.md  LICENSE.md      # FR-27 (t7) — stay here, next to the data-access code
│   │   ├── discovery.rs         # DA*.aspx scraping, rotating tokens (FR-7)
│   │   ├── fetch.rs             # retries + backoff + politeness gate (NFR-9)
│   │   ├── cache.rs             # raw payload → db::raw_cache (FR-8)
│   │   ├── parse.rs             # Format::{Json,Xml} dispatch (t5, shared with t6)
│   │   ├── parse_json/          # A2: current-legislature JSON exports
│   │   │   ├── mod.rs  iniciativas/  deputado/  vote/{mod.rs,blocks.rs}
│   │   ├── parse_xml/           # A2: historical XML/XSD + DAR (t6)
│   │   │   └── mod.rs  dar.rs  legislatura.rs
│   │   ├── dataset_current.rs   # FR-31 phase 1 (t5)
│   │   └── dataset_backfill.rs  # FR-31 phase 2, one legislature per run (t6)
│   ├── crosscheck/              # bounded context: FR-28 verification (t8)
│   │   └── mod.rs  sources.rs  compare.rs
│   └── bin/
│       ├── ingest.rs            # ingestion CLI (t5, extended by t6)
│       └── quality_check.rs     # FR-28 gate tool (t8)
├── tests/
│   ├── api_contract.rs          # envelope/error/pagination/gate (t2)
│   ├── api_deputados.rs         # t3 — grandfathered name
│   ├── api_iniciativas.rs       # t4 — grandfathered name
│   └── domain_norm.rs           # t1
└── docs/
    ├── privacy/art30-processing-record.md      # NFR-4 (t7)
    └── notes/vote-source-gap.md                # A3: per-legislature vote-carrier report (t5, t6)
```

`src/router.rs` (scaffold) was replaced by `src/api/mod.rs` in t2; `src/db.rs` by `src/db/pool.rs`
in t1. `src/ingestion/fixtures/*.json.txt|*.xml` hold the trimmed upstream samples.

## Dependency rules

- `domain/` → nothing in this crate, std (+`chrono` types) only. It is the shared kernel.
- `db/` → `domain/`, `state/`. Nothing else. `sqlx` and SQL strings appear nowhere else in the crate
  (`db::migration_task` is the only migrator caller).
- `api/` → `db/`, `domain/`, `state/`. `api/` never builds SQL, never names a table (so
  `votacao_partido` is invisible to it, A3), and never imports `ingestion/` or `crosscheck/`.
- `ingestion/` → `db/`, `domain/`, `state/`. Never imports `api/`, never starts a listener; no
  handler calls `ingestion/` (AD-4).
- `crosscheck/` → `db/`, `domain/`. Read-mostly; writes only `data_quality_check`. Not imported by
  `api/`.
- `src/bin/*` and `src/main.rs` are composition roots: any import allowed, no business logic
  (≤ ~40 lines each).
- One module never reaches into a sibling's private internals; use only the `pub` surface declared
  in its `mod.rs`. New cross-module needs are spec'd by tech-lead, not `pub(crate)`-widened.
- Every new file lands in the tree above; a **new** directory beyond it requires a tech-lead ruling
  (A2 lists the pre-approved ones). No `utils/`, no `helpers/`, no temporary location — and no new
  Portuguese-named file (Language of code). `src/lib.rs`, `src/db/mod.rs`, `src/db/read/mod.rs`,
  `src/ingestion/mod.rs` module lists are append-only lines.
- **Migrations are append-only and numbered:** `0001`–`0049` schema (t1), `0050`–`0099` ingestion
  (t5/t6), `0100`+ crosscheck (t8). Take the next free number after rebasing on `main`; never edit
  or renumber a merged migration.
- `Cargo.toml` has one owner at a time: t1 → t9 → t2 → t3 → t4 → t5 → t6 → t8 (t5 branches after t9
  and runs parallel to t2–t4 on disjoint files). `tokio` stays `["rt-multi-thread","macros","net",
  "time"]`; no widening without a ruling.

## Audit checklist

- [ ] code matches `Style: Idiomatic` (no trait-object class emulation, no combinator chains where
      `?` reads better, no `unwrap`/`panic` on a request path)
- [ ] **Language of code:** new identifiers, files, comments, doc-comments, test names, non-user
      facing log/error strings, commit message and branch name are all English; Portuguese appears
      only in user-visible strings, `error.message`/`details[].message`, official-record values, the
      closed schema/route vocabulary, and the fixed grandfathered file list — and no retroactive
      rename churn is bundled into the diff
- [ ] boot honors A1: no `expect`/`unwrap` on any DB or migration call; the server starts with
      Postgres down and answers 503; the only shared mutable state is `SchemaState`
- [ ] files < 200 lines and functions < 30 lines; every over-limit module became a **pre-approved**
      directory (A2), not a big file; `wc -l` evidence in the PR body
- [ ] `serde` discipline: container-level `rename_all`, `default` on optionals, no
      `deny_unknown_fields`; AR keys as aliases/literals only, holding struct fields English
- [ ] A3: no `voto` row that the AR source did not state; party-level data only in
      `votacao_partido`; nothing in `api/` reads it
- [ ] code matches `Architecture: Modular Monolith` — every new file lands in the declared tree
- [ ] dependency rules respected: `domain` imports nothing; `sqlx` only in `db/`; no
      `api → ingestion` edge; no sibling-private access
- [ ] migrations appended within the reserved range; none edited or renumbered
- [ ] naming: English snake_case identifiers and contract fields; Portuguese only where the Language
      of code section allows it; contract endpoint names unchanged
- [ ] no chamber/house/senate structure anywhere (NFR-7); all `*_id` opaque `String` (AD-6)
- [ ] no secret, token, or credential literal in any file, fixture, or log line (NFR-12)
- [ ] tests mutate no env and pass with Postgres both down and up (NFR-13)
- [ ] no abstraction smuggled in (e.g. a generic repository trait with one implementer)
- [ ] deviations carry a spec-approved exception noted in the diff — approved by tech-lead only
