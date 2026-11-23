# `docs/privacy/` — backend privacy artifacts

- **[`art30-processing-record.md`](./art30-processing-record.md)** — the backend team's
  GDPR **art. 30(1)** record of processing activities (SPEC **NFR-4**): lawful basis
  (art. 6(1)(e) + art. 9(2) + Lei 58/2019 / art. 85), data subjects, recipients,
  retention, rights route, and the official-records-only rule (**NFR-3**).

- **FR-26 privacy notice (cross-repo, not this folder):** the user-facing GDPR privacy
  notice required by SPEC **FR-26** lives at **workspace level** in
  `/workspace/PTrack/docs/` (outside all three git repos, per AD-2) and is linked from
  the web footer, the mobile About section and the store listing. It is the counterpart
  of this backend record, not a file owned by this repo — if it does not exist yet, it is
  a separate cross-repo item escalated to tech-lead (t7 spec, Dependencies/notes).

- **Attribution (FR-27):** the source-attribution and reuse-terms text the apps copy
  into their About/footer lives next to the ingestion code:
  [`../../src/ingestion/ATTRIBUTION.md`](../../src/ingestion/ATTRIBUTION.md) and
  [`../../src/ingestion/LICENSE.md`](../../src/ingestion/LICENSE.md).
