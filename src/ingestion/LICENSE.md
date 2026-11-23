# Licence / reuse terms — `ptrack-backend`

Status: **partial** — dataset terms are settled; this repository's **code licence is
UNDECIDED**. Every statement traces to `/workspace/PTrack/plan.md` (Legality summary) or
`/workspace/PTrack/docs/SPEC.md` (Rev 2); nothing here is invented.

## Datasets (settled)

- All parliamentary data served by this API is **Assembleia da República open data**,
  reused under the attribution-only terms recorded in
  [`ATTRIBUTION.md`](./ATTRIBUTION.md): free reuse with only the source attribution
  ("devendo apenas ser mencionada a fonte — Assembleia da República"), plus the
  Lei 68/2021 / Directive (EU) 2019/1024 / Lei 26/2016 rule to mention the source **and**
  the date of the last update.
- This repository stores **no third-party licensed corpus**: the raw cache (`raw_fetch`)
  and the normalized tables hold only AR-published datasets (plan.md; SPEC FR-8).

## Independent-source data — verification only (t8)

Any independent-source data touched by the vote cross-check (t8) — quemvotou.pt,
openar.pt, parlamentodb — is used for **verification only and is never redistributed**:
compared in-process, discrepancies logged with source URLs; no such content is stored or
re-published as data (plan.md step 7; SPEC FR-28).

## Code licence — UNDECIDED

**UNDECIDED — tech-lead/user to confirm.** SPEC.md and plan.md do not specify a licence
for this repository's source code, and none is invented here. Options to choose from:

- **MIT** or **Apache-2.0** — permissive, maximises downstream reuse
- **MPL-2.0** — file-level copyleft, keeps modifications to this repo open
- **No licence (all rights reserved)** — the legal default if nothing is chosen

Until one is selected: no SPDX headers are added, no `LICENSE` file claims terms, and no
public release treats the code as openly licensed.

## Out of v0 scope

A per-dataset licence audit for **CNE**, **Diário da República** and **Tribunal
Constitucional** data is **out of v0 scope** — those datasets are not ingested in v0 —
and must be completed before any future redistribution of them (plan.md, open items).
