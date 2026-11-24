# Golden replay baseline policy (tech-lead ruling, 2026-11-24)

Authority: tech-lead. Binding for `tests/golden_response.rs`, `tests/golden/**`, and every
future item that touches them (t6, t8, and any refactor claiming "no wire change").
Surfaced during the token-redaction QA pass; the failure is environmental (snapshot DBs
`ptrack_t1b_post/pre` lost in the box rebuild + legitimate AR portal drift), not branch-caused.

## R1 — The baseline follows legitimately moved source data (one-time re-capture)

The 10 bodies in `tests/golden/before/` are **re-captured from the current re-ingested
state** and become the new baseline. Precedent: t1b R10 (baseline moves when source data
legitimately moves). The original AC3 proof (pre-sweep vs post-sweep byte-identity on the
same rows, 10/10) was established at merge `c0e663c` and remains on record in the merge
commit and QA report — it is a historical proof, not a standing requirement to reproduce
the lost 2026-11-24 row state. `provenance.json` records this explicitly.

## R2 — Golden gates run ONLY against the committed snapshot, never a live-ingested DB

After re-capture the baseline is frozen by committed artifacts:

- `tests/golden/seed/golden_seed.sql.gz` — `pg_dump` of the capture-time DB (schema after
  all migrations + data, including the `path=FAKE`-redacted `ingestion_freshness.source_url`
  rows; if the dump exceeds ~5 MB it may be replaced by a committed deterministic seed
  generator, but committed bytes beat re-ingest always).
- `tests/golden/provenance.json` — capture manifest: `data_as_of`, git commit of the code
  that served the capture, re-capture date + reason, row counts per endpoint-relevant table.

A golden run means: create a throwaway DB (`ptrack_golden`), restore the seed, point
`PTRACK_GOLDEN_DSN` at it. The live `ptrack` DB is for `db_live`/`api_contract` suites only.
Re-capture of the baseline is a **tech-lead-approved event** (portal re-ingest, migration
changing data semantics), recorded as a new `provenance.json` + fresh seed dump.

## R3 — Mismatched/absent snapshot ⇒ both gates self-skip with a printed reason; never exit 101

`golden_body_shapes_replay_identically` hard-failing on portal drift is a false positive;
the old claim that the shape gate is data-independent is **withdrawn** (array lengths and
null-vs-value typings move with the rows). The gate stays strict in its comparison — do NOT
loosen `shape()`; determinism comes from R2, not from a weaker gate.

Both gated tests share one DB guard, run before any comparison:

1. `PTRACK_DB_TESTING=1` unset → skip (unchanged).
2. Query target DB's `data_as_of` + row counts; compare against `provenance.json` →
   mismatch → `eprintln!("golden gate SKIPPED: target DB is not the captured baseline —
   restore it: <one-line psql restore command from tests/golden/seed/>")` and return.
3. Only a state-matched DB may produce a hard failure (exit 101). A mismatch failure is a
   **defect in the harness**, not a finding.

Anti-vacuity is preserved without a DB — these always run in every `cargo test`:

- `replay_detects_a_renamed_wire_field`, `replay_detects_a_dropped_wire_key` (unchanged).
- `golden_baseline_manifest_is_coherent` (new): `provenance.json` parses, seed artifact
  exists in-tree, every `CASES` stem has a capture body; it also pins
  `provenance.json`'s per-table counts to the seed dump's COPY blocks, so the
  manifest can never drift silently from the committed seed.
- CI job `golden`: provisions `ptrack_golden` from the seed and asserts neither gated test
  reports the SKIP line (fail the job on "golden gate SKIPPED" in test output). Local
  skips are allowed; CI skips are not. *(not shipped — backlog; no CI infra in v0)*

## R4 — Redaction branch disposition

The redaction item is not blocked by this ruling and must not re-capture or touch the
golden harness in its branch. QA verdict for the tip (`9ef732d`): the golden shape-gate
failure is recorded as **environmental (pre-existing at base `7336e95`, identical diff)**
— verdict proceeds on the redaction ACs; baseline work ships as the separate item below.

## How to run (post-policy)

```sh
createdb ptrack_golden
zcat tests/golden/seed/golden_seed.sql.gz | psql -q ptrack_golden
PTRACK_DB_TESTING=1 PTRACK_GOLDEN_DSN=postgres://localhost/ptrack_golden \
  cargo test --test golden_response
```
