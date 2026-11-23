# Art. 30(1) record of processing activities — PTrack backend (v0)

**Maintained by:** the backend team (`ptrack-backend`) · **Scope:** the API server and the
ingestion binary — the backend's own controller/processor entries (SPEC NFR-4).
**Status:** internal record. This documents the basis and the rule; it is **not** a
compliance guarantee, and no regulatory approval has been obtained or is claimed.

## 1. Controller / processor identity

| Role | Identity |
|---|---|
| Controller | `TBD-by-owner` |
| DPO / contact for data-protection matters | `TBD-by-owner` |
| Joint controllership with the frontend/mobile apps | `TBD-by-owner` (the published privacy notice itself is the FR-26 artifact — see §9) |

## 2. Processing activities (art. 30(1)(a)–(b))

| Activity | Purposes | Lawful basis |
|---|---|---|
| Ingest Assembleia da República open datasets, cache them raw, normalize them into Postgres | Publish parliamentary roll-call records for **transparency** (SPEC NFR-4) | GDPR **art. 6(1)(e)** — processing in the performance of a task carried out in the public interest |
| Serve the read-only `/api/v1` API | Same purpose; **public read-only API**, no accounts, no logins (NFR-5) | GDPR art. 6(1)(e) |

### Special-category condition (art. 9)

Nominal roll-call votes plus party affiliation can reveal **political opinions** —
special-category data under GDPR **art. 9(1)** (plan.md). Processing therefore rests on an
**art. 9(2)** condition grounded in **substantial public interest with a basis in
Portuguese law** (plan.md; SPEC NFR-4 — FR-26 cites the (g) condition), reinforced by
**Lei 58/2019**'s freedom-of-expression/journalism carve-out, the GDPR **art. 85**
derogation. Verbatim from plan.md (Legality summary):

> "A proteção de dados pessoais, nos termos do RGPD e da presente lei, não prejudica o
> exercício da liberdade de expressão, informação e imprensa, incluindo o exercício da
> atividade de investigação jornalística."

## 3. Categories of data subjects (art. 30(1)(c))

- **Deputados** (members of the Assembleia da República) — the only category.
- No users of the API are processed beyond what is technically incidental (NFR-5): no
  accounts, no logins, no analytics, no third-party trackers.

## 4. Categories of personal data + special categories (art. 30(1)(d)–(e))

- Personal data: name, party affiliation, vote, date, initiative, source link — i.e. the
  official record only (NFR-3, §7 below).
- Special-category data: **political opinions** inferred from nominal votes and
  affiliation — this is why the art. 9(2) condition above is required.

## 5. Categories of recipients (art. 30(1)(f))

**None.** The API is public and read-only; no data is disclosed to recipients, there is
no analytics, no advertising, no third-party tracker, and no account system (NFR-5).

## 6. Transfers to third countries + retention (art. 30(1)(g)–(h))

- Third-country transfers: none defined in v0 (hosting `TBD-by-owner`).
- Storage: **Postgres 15** — raw cache (`raw_fetch`) + normalized tables; hosting
  `TBD-by-owner`.
- Retention: the raw cache is retained **until superseded** by re-ingestion (see
  `PTRACK_RAW_RETENTION` in t5, default keep-all); normalized rows are replaced
  atomically on re-ingestion (idempotent replace, FR-14). No retention of any user data
  exists in v0 because no user data is collected (NFR-5).

## 7. Official-records-only rule — hard engineering constraint (NFR-3)

Only these fields are ever published: **name, party, vote, date, initiative, source
link**. There is **no enrichment** with non-official data and **no user-generated
content about identifiable individuals** in v0. This is implemented by the t1 schema:

- `deputado.name`, `deputado.source_url`
- `mandato.partido_id` / `partido` (party), `voto.party_acronym` (affiliation at vote time)
- `voto.vote` (official-records vote vocabulary), `votacao.vote_date` (date)
- `iniciativa.title|number|tipo|estado` (initiative), `iniciativa.source_url`,
  `votacao.source_url` (source link)

Any future field outside this list requires a spec change (SPEC NFR-3), not a code
shortcut.

## 8. Rights of data subjects (art. 30(1)(d) — exercise route)

- Contact: `TBD-by-owner` (placeholder — no personal contact details are recorded in this
  repository).
- Note: objections concern the **accuracy of the official record** and are addressed by
  **re-ingestion from the Assembleia da República source**, not by deletion — the
  published facts are the AR's public record (NFR-3, plan.md).

## 9. Relationship to the FR-26 privacy notice

The user-facing privacy notice required by **FR-26** is a workspace-level (cross-repo)
document linked from all three apps; this record is the backend team's **internal**
counterpart under **NFR-4**, not a replacement. See [`README.md`](./README.md) in this
folder.

## Citations

GDPR (Regulation (EU) 2016/679) art. 6(1)(e), art. 9(1), art. 9(2), art. 85 ·
Lei 58/2019 (transposing the art. 85 derogation; quote above verbatim from plan.md) ·
SPEC.md Rev 2: FR-26, NFR-3, NFR-4, NFR-5 · plan.md "Legality summary" and step 5 ·
API_CONTRACT.md §7 (attribution carried on every 2xx). No statute, decision or authority
is cited beyond these sources.
