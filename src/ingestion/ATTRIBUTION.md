# Attribution — Assembleia da República open data

**Applies to:** all code and data under `src/ingestion/` (FR-27; NFR-1, NFR-2).
**Traceability:** every legal claim below comes from `/workspace/PTrack/plan.md`
("Legality summary") or `/workspace/PTrack/docs/SPEC.md` (Rev 2). Nothing here is legal
advice, and no regulatory approval has been obtained or is claimed.

## Source

- Publisher: **Assembleia da República** (AR).
- Open-data portal: <https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx>
- The address `https://dadosabertos.parlamento.pt` does **not resolve** and must never be
  cited as the source (plan.md, Legality summary).

## Reuse terms — the AR's own condition

The AR's official terms: the data may be freely reused by anyone, with only a
source-attribution requirement — **"devendo apenas ser mencionada a fonte — Assembleia da
República"**. No registration, no fee (plan.md, Legality summary).

## Statutory frame for bulk reuse

- **Lei 68/2021** (transposing **Directive (EU) 2019/1024**) and **Lei 26/2016** (access to
  administrative documents and reuse of administrative documents) additionally govern bulk
  reuse: reusers must mention **the source and the date of the last update** (plan.md).
- PTrack's API satisfies the "date of the last update" half through
  `meta.attribution.data_as_of` (API_CONTRACT.md §2/§7; FR-2, NFR-2): the apps **render**
  that value wherever attribution appears and must **never hard-code** a date (SPEC NFR-2).

## Copyright position (CDADR, DL 63/85)

- **art. 7** excludes from protection "os textos propostos e os discursos proferidos
  perante assembleias ou outros órgãos colegiais" (and political speeches).
- **art. 8** excludes compilations of conventions, laws, regulations, reports and
  administrative or judicial decisions.
- Consequence: legislative texts and plenary records are freely republishable (plan.md).

## Non-affiliation (NFR-6, FR-20)

PTrack is an independent project. It is **not** a government or political entity and does
**not** represent one. Nothing published from this repository may be presented as an
official publication of the Assembleia da República or of any political actor.

## How to attribute — copy this block (web footer, mobile About, store listing)

The three apps must stay consistent; copy verbatim:

```text
Dados: Assembleia da República — https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx
Atualizado em: {{data_as_of}}
```

`{{data_as_of}}` is filled from the API's `meta.attribution.data_as_of` — never a
hard-coded date (NFR-2). The strings must match the contract exactly (QA diffs them,
API_CONTRACT.md §2/§7):

| Contract field  | Exact value                                                             |
|-----------------|-------------------------------------------------------------------------|
| `source_name`   | `Assembleia da República`                                              |
| `source_url`    | `https://www.parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx`        |
| `data_as_of`    | rendered from the API response, never hard-coded (NFR-2)                |

## Prior art (precedent, not a data source)

Projects already reusing AR open data under the same attribution rule (plan.md):
quemvotou.pt, openAR (openar.pt + api.openar.pt), votoavoto.pt,
fsmunoz/parlamentodb, centraldedados/parlamento, oparlamento.pt. They are cited here as
precedent only — PTrack takes no data from them (verification-only rule:
[`LICENSE.md`](./LICENSE.md)).
