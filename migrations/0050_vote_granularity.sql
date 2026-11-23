-- t5-ingestion-current: vote granularity the AR JSON actually publishes
-- (tech-lead ruling A3, migrations 0050-0099 reserved for ingestion).
--
-- The current-legislature Iniciativas export states roll-call outcome fields
-- and party-level block votes, but no deputy-level ballots. These columns and
-- this table capture exactly what the source states; `voto` remains untouched
-- (A3: never expand a party block into deputy ballots).

ALTER TABLE votacao ADD COLUMN unanime boolean NULL,
                    ADD COLUMN meeting text NULL,          -- reuniao
                    ADD COLUMN meeting_type text NULL,     -- tipoReuniao
                    ADD COLUMN publication text NULL,      -- publicacao (DAR reference -> t6's join key)
                    ADD COLUMN outcome_raw text NULL;      -- resultado, verbatim

CREATE TABLE votacao_partido (                              -- party-level block vote, as published
    votacao_id text NOT NULL REFERENCES votacao (id),
    party_key  text NOT NULL,                               -- acronym as published (opaque, AD-6)
    vote       text NOT NULL CHECK (vote IN ('favorable','against','abstention','absent','other')),
    raw_vote   text NULL,
    member_count int NULL,
    PRIMARY KEY (votacao_id, party_key, vote)
);

-- Roll-calls are read through their initiative and by their gazette reference
-- (t6 attaches DAR nominal votes through `publication`).
CREATE INDEX votacao_partido_votacao_id_idx ON votacao_partido (votacao_id);
CREATE INDEX votacao_publication_idx ON votacao (publication);
