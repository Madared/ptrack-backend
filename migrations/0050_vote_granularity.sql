-- t5-ingestion-current: vote granularity the AR JSON actually publishes
-- (tech-lead ruling A3, migrations 0050-0099 reserved for ingestion).
--
-- The current-legislature Iniciativas export states roll-call outcome fields
-- and party-level block votes, but no deputy-level ballots. These columns and
-- this table capture exactly what the source states; `voto` remains untouched
-- (A3: never expand a party block into deputy ballots).
--
-- Table/column names are English from the start (STYLE rev 5: new SQL
-- identifiers must not extend the legacy Portuguese set; where A3's older
-- text prints `votacao_partido`, the rev-5 override is `party_block_votes`).
-- `votacao` and `voto` below are t1's merged legacy tables, referenced as-is.

ALTER TABLE votacao ADD COLUMN unanimous boolean NULL,
                    ADD COLUMN meeting text NULL,          -- reuniao
                    ADD COLUMN meeting_type text NULL,     -- tipoReuniao
                    ADD COLUMN publication text NULL,      -- publicacao (gazette reference -> join key)
                    ADD COLUMN outcome_raw text NULL;      -- resultado, verbatim

CREATE TABLE party_block_votes (                            -- party-level block vote, as published
    roll_call_id   text NOT NULL REFERENCES votacao (id),
    party_acronym  text NOT NULL,                           -- acronym as published (opaque, AD-6)
    vote           text NOT NULL CHECK (vote IN ('favorable','against','abstention','absent','other')),
    raw_vote       text NULL,
    member_count   int NULL,
    PRIMARY KEY (roll_call_id, party_acronym, vote)
);

-- Roll-calls are read through their initiative and by their gazette reference
-- (a later pass attaches recorded votes through `publication`).
CREATE INDEX party_block_votes_roll_call_id_idx ON party_block_votes (roll_call_id);
CREATE INDEX votacao_publication_idx ON votacao (publication);
