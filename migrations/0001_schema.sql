-- t1-schema-domain: full PTrack serving schema (backend-internal per FR-10/AD-3).
-- Opaque text ids everywhere (AD-6); unicameral — no chamber discriminator (NFR-7).
-- Search columns (*_norm) are written by ingestion via domain::norm (FR-29/FR-30),
-- never by DB triggers (no unaccent dependency — tech-lead decision 1).

CREATE TABLE legislatura (
    id         text PRIMARY KEY,
    number     int  NOT NULL UNIQUE,
    start_date date NOT NULL,
    end_date   date NULL
);

CREATE TABLE partido (
    id      text PRIMARY KEY,
    acronym text NOT NULL,
    name    text NOT NULL
);

CREATE TABLE deputado (
    id         text PRIMARY KEY,
    name       text NOT NULL,
    name_norm  text NOT NULL,
    source_url text NULL
);

-- One row per person x legislature mandate (contract §5.3 list row, decision 3).
CREATE TABLE mandato (
    deputado_id    text NOT NULL REFERENCES deputado (id),
    legislatura_id text NOT NULL REFERENCES legislatura (id),
    partido_id     text NULL REFERENCES partido (id),
    constituency   text NULL,
    PRIMARY KEY (deputado_id, legislatura_id)
);

CREATE TABLE iniciativa (
    id              text PRIMARY KEY,
    legislatura_id  text NOT NULL REFERENCES legislatura (id),
    title           text NOT NULL,
    title_norm      text NOT NULL,
    number          text NULL,
    number_norm     text NULL,
    tipo            text NOT NULL,
    estado          text NULL,
    last_event_date date NULL,
    source_url      text NULL
);

-- Authorship has no AR cad id in the export: position is a deterministic
-- per-iniciativa ordinal, so re-ingesting the same payload is a no-op (FR-14).
CREATE TABLE author (
    iniciativa_id  text NOT NULL REFERENCES iniciativa (id),
    position       int  NOT NULL,
    name           text NOT NULL,
    party_acronym  text NULL,
    PRIMARY KEY (iniciativa_id, position)
);

-- id = hex sha256(iniciativa_id|event_date|''|tipo|descricao) — deterministic,
-- computed in Rust by db::write (domain event key).
CREATE TABLE iniciativa_event (
    id             text PRIMARY KEY,
    iniciativa_id  text NOT NULL REFERENCES iniciativa (id),
    event_date     date NULL,
    tipo           text NOT NULL,
    descricao      text NULL,
    ordinal        int  NOT NULL DEFAULT 0
);

CREATE TABLE votacao (
    id             text PRIMARY KEY,
    iniciativa_id  text NOT NULL REFERENCES iniciativa (id),
    legislatura_id text NOT NULL REFERENCES legislatura (id),
    vote_date      date NOT NULL,
    title          text NULL,
    result         text NULL,
    source_url     text NULL
);

-- §5.8 row: one ballot per deputy per roll-call; party_acronym is the
-- affiliation at vote time. FR-6 vocabulary; raw_vote is stored ONLY for
-- 'other' (contract §4; QA must not see it populated otherwise).
CREATE TABLE voto (
    votacao_id    text NOT NULL REFERENCES votacao (id),
    deputado_id   text NOT NULL REFERENCES deputado (id),
    vote          text NOT NULL CHECK (
        vote IN ('favorable', 'against', 'abstention', 'absent', 'other')
    ),
    raw_vote      text NULL,
    party_acronym text NULL,
    PRIMARY KEY (votacao_id, deputado_id),
    CHECK ((vote = 'other') = (raw_vote IS NOT NULL))
);

-- FR-8 audit trail: every fetched payload, content-hash deduped.
CREATE TABLE raw_fetch (
    id             bigserial PRIMARY KEY,
    dataset        text NOT NULL,
    legislatura_id text NULL,
    source_url     text NOT NULL,
    fetched_at     timestamptz NOT NULL DEFAULT now(),
    sha256         text NOT NULL,
    media          text NOT NULL,
    payload        text NOT NULL,
    UNIQUE (source_url, sha256)
);

-- FR-31 freshness; upserted inside the same transaction as the data replace
-- (tech-lead decision 4). legislature_id is an opaque legislatura id.
CREATE TABLE ingestion_freshness (
    dataset         text NOT NULL,
    legislature_id  text NOT NULL,
    last_success_at timestamptz NOT NULL,
    source_url      text NOT NULL,
    row_count       int NOT NULL DEFAULT 0,
    PRIMARY KEY (dataset, legislature_id)
);
