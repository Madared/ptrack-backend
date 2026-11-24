# ptrack-backend

Rust API service for **PTrack** — a read-only, non-partisan transparency product over
Portugal's **Assembleia da República (AR)** open data: who the deputados are, what
iniciativas are in flight, and how each deputado voted.

This repo is the **single data/API authority** for PTrack. It owns AR ingestion, the
Postgres database, and the domain model, and it is the **producer of the `/api/v1`
contract** that `ptrack-frontend` and `ptrack-mobile` build against. Nothing outside
this repo talks to the database; the two consumer apps depend only on
[`../docs/API_CONTRACT.md`](../docs/API_CONTRACT.md).

## Stack

- **Rust**, edition 2024
- **axum 0.8** (`0.8.9`) — HTTP serving
- **sqlx 0.8** (`runtime-tokio`, `tls-rustls`, `postgres`) — Postgres + migrations
- **PostgreSQL 15**
- `tokio 1.54` (`rt-multi-thread`, `macros`, `net`, `time`), `serde` / `serde_json`, `tower 0.5` (`util`, dev-dependency used in tests)

> The Rust toolchain on this box is installed via **rustup** (`rustc`/`cargo` 1.99.1
> stable, `~/.cargo/bin` on `PATH`). `cargo` is required for building, testing, and
> running migrations.

## Commands

| Command | What it does |
|---|---|
| `cargo build` | Compile the crate |
| `cargo test` | Run the test suite (no live Postgres needed — the pool is lazy) |
| `cargo run` | Serve the API on **`:8080`** (`0.0.0.0:8080`) |

Operational endpoints today:

- `GET /readyz` — `200` iff the schema is migrated AND `SELECT 1` passes; `503`
  otherwise (FR-14, NFR-10; the pool is `connect_lazy` + 3 s acquire timeout and
  migrations run in a background retry task, so the server boots and stays up
  even with Postgres down — A1).
- `GET /api/v1/...` — the contract surface (§6); every request answers `503
  service_unavailable` JSON until migrations complete (`api::gate`).
- Live since t3 (§5.1–§5.5): `/legislaturas`, `/partidos`, `/deputados`
  (filters `legislatura_id`, `partido_id`, `?q=`), `/deputados/{id}`,
  `/deputados/{id}/votos`.
- Live since t4 (§5.6–§5.8): `/iniciativas` (filters `legislatura_id`, `tipo`,
  `estado`, `?q=` over title + official number), `/iniciativas/{id}` (events +
  `votes_summary`, `null` until deputy-level ballots are ingested — A3),
  `/iniciativas/{id}/votos`. The whole contract §5 surface is now served.
- `GET /hello` is gone (scaffold removed with t2).

All API routes live under `http://localhost:8080/api/v1`
(`/readyz` stays unversioned and ops-only).

## Environment

- **`DATABASE_URL`** — Postgres connection string. Defaults to
  `postgres://localhost/ptrack` when unset.
- **No credentials are needed on this box** — PostgreSQL here uses trust auth on
  localhost.
- **No secrets in this repository** (NFR-12): all configuration comes from the
  environment, never from committed files, and never with embedded credentials.

## Postgres provisioning (verified on this box)

These are the facts for the current container:

- Installed via **apt** — PostgreSQL **15** (Debian packaging).
- Start the cluster:

  ```sh
  pg_ctlcluster 15 main start
  ```

- The database **`ptrack`** exists and was created **empty**. Migrations are this
  repo's dev work: **sqlx migrations** live here and the schema is **backend-internal**
  (AD-3) — it is not specified in any cross-repo document.
- **No auto-start after reboot** (there is no systemd here). After a container restart,
  run:

  ```sh
  pg_ctlcluster 15 main start
  ```

- Connection check:

  ```sh
  psql -h localhost -d ptrack -c 'select 1'
  ```

## Architecture notes

- **Ingestion is a separate runnable module/binary** in this repo (AD-4), sharing the
  domain crate — manual or scheduled, **never** in the axum request path, so ingestion
  failures cannot take down the serving path (FR-14, NFR-10).
- **The DB schema is backend-internal** (AD-3, FR-10). Contract conformity is achieved
  with **endpoint-layer transforms**: the messy AR export shapes (PascalCase keys,
  per-legislature schema drift, XML vs JSON) are normalized behind stable endpoints.
- **IDs are opaque strings passed through from the AR source** (AD-6) — no surrogate
  keys, guaranteeing idempotent re-ingestion and stable cross-references.
- **Unicameral model** (NFR-7): Portugal has a single chamber. No "house & senate" or
  chamber-discriminator structures anywhere in schema, endpoints, or payloads.
- Ingestion ordering (FR-31, AD-12): the **current legislature first and completely**,
  then historical legislatures II→current, one at a time, each atomically.

## API producer obligations

This repo is the **producer**; the contract is the source of truth — where code and
[`../docs/API_CONTRACT.md`](../docs/API_CONTRACT.md) disagree, the contract wins.

- **Vote completeness (A4 §7 as amended by A4.1):** PTrack publishes only what the AR records
  nominally — **recorded divergences** (deputies explicitly named in a roll call's `detalhe`,
  resolved by official or published parliamentary name) plus any **full nominal roll call** the AR
  prints; all other votes are served at group level and `votes_summary` is published only where
  complete named ballots exist. **An empty or short vote list means "the AR did not record
  individual ballots", not "no one voted".** Coverage numbers live in
  `ingestion_freshness.row_count_detail`; see
  [`docs/notes/vote-source-gap.md`](docs/notes/vote-source-gap.md).

- **Attribution meta on every 2xx** (§7, normative for producers): `meta.attribution`
  with `source_name`, `source_url`, `data_as_of` is mandatory; a 2xx without it is
  contract-nonconformant. `data_as_of` is the **ingestion timestamp of the underlying
  dataset, not the request time** (§7.3).
- **Error model** (§3, FR-3): every non-2xx is `{"error": {"code","message","details"?}}`
  with codes `invalid_parameter` (400), `not_found` (404), `internal_error` (500),
  `service_unavailable` (503). `details` only on 400s; no HTML error pages, ever.
- **Pagination caps** (§2, FR-4): `?page` (1-based, default 1), `?page_size`
  (default 25, **max 100** — `> 100` → `400 invalid_parameter`); out-of-range page
  returns `data: []` with 200; list endpoints carry `meta.pagination`.
- **`?q=` search semantics** (§2, FR-29/FR-30): case- and diacritic-insensitive
  substring match — deputados on `name`, iniciativas on `title` + official number;
  **AND-combined** with the endpoint's other filters; no relevance ranking in v1; no
  matches → `200` with `data: []` and valid pagination. There is no `/search` endpoint
  (AD-11).
- **Reference data** (§5.9): populate `meta.datasets[].last_updated` and `meta.filters`
  (accepted `tipo`/`estado` catalogs plus the searchable-field catalogs) so consumers
  build filter/search UIs from data rather than hard-coded lists.
- **Vote vocabulary** (§4, FR-6): `favorable | against | abstention | absent | other`,
  with the unmapped original string in `raw_vote`.
- **Versioning tolerance** (§8, AD-5): changes within `/api/v1` are additive only.

## Governing requirements

From [`../docs/SPEC.md`](../docs/SPEC.md) (backend work package in
[`../docs/REPO_READINESS.md`](../docs/REPO_READINESS.md) §1):

- **FR-7** — Ingestion discovers AR download URLs at runtime by scraping the open-data
  portal; rotating tokens are never constructed offline.
- **FR-8** — Every fetch is cached raw with its source URL and fetch timestamp, auditable.
- **FR-9** — Parsers normalize all AR formats across all ingested legislatures: bare
  JSON/PascalCase for the current one, XML/XSD (DAR series) for historical backfill.
- **FR-10** — Postgres schema and sqlx migrations are entirely backend-internal, never
  published in a cross-repo document.
- **FR-11** — Serve `GET /api/v1/deputados` (filters `legislatura_id`, `partido_id`, `q`)
  and `GET /api/v1/deputados/{id}` (incl. `source_url`) per the contract.
- **FR-12** — Serve `GET /api/v1/iniciativas` (filters `legislatura_id`, `tipo`, `estado`,
  `q`) and `GET /api/v1/iniciativas/{id}` (incl. `events` and `votes_summary`).
- **FR-13** — Serve `GET /api/v1/iniciativas/{id}/votos` and
  `GET /api/v1/deputados/{id}/votos`, paginated, using the FR-6 vote vocabulary.
- **FR-14** — Ingestion is idempotent and all-or-nothing per dataset: a failed run never
  partially replaces served data; `/readyz` keeps its 200/503 semantics.
- **FR-29** — Free-text `?q=` on deputados: case- and diacritic-insensitive name match,
  AND-combinable with the other filters.
- **FR-30** — Free-text `?q=` on iniciativas: case- and diacritic-insensitive match on
  title **and official number** (e.g. `12/XVII`), AND-combinable with the other filters.
- **FR-31** — Ingestion ordering: current legislature first and complete, then II→current
  backfill one legislature at a time, atomically, with per-dataset freshness reported in
  `meta.attribution.data_as_of` and `meta.datasets[].last_updated`.

## Branch model (ratified)

`main` holds shippable work; feature work happens on **`feat/<slug>`** branches merged
back with **`--no-ff`** (conventional commits, reviewed before merge).

### Release checks

Before tagging a release, run `cargo test --test golden_response` — the manual
equivalent of the CI `golden` job; any `golden gate SKIPPED` line in its output
blocks the release.

## Documentation

| Document | Role |
|---|---|
| [`../docs/SPEC.md`](../docs/SPEC.md) | Project specification (Rev 2) — FR/NFR/AD source of truth |
| [`../docs/API_CONTRACT.md`](../docs/API_CONTRACT.md) | The `/api/v1` contract this repo implements |
| [`../docs/REPO_READINESS.md`](../docs/REPO_READINESS.md) | Per-repo work packages, acceptance criteria |
| [`../plan.md`](../plan.md) | Scaffold + legality summary + data-source analysis |
| [`src/ingestion/ATTRIBUTION.md`](src/ingestion/ATTRIBUTION.md) | FR-27 attribution + reuse terms for AR open data (next to the ingestion code) |
| [`docs/privacy/`](docs/privacy/) | GDPR art. 30 processing record (NFR-4) + pointer to the cross-repo FR-26 privacy notice |
