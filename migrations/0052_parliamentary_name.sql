-- t5-ingestion-current, tech-lead ruling A4.1: the AR `detalhe` prints the
-- parliamentary short name ("Rui Rocha"), not the official full name stored
-- in `name_norm` ("Rui Nuno de Oliveira Garcia da Rocha"). The short name is
-- published data (`DepNomeParlamentar`), so it is stored as a SECOND exact
-- lookup key for recorded divergers - never served (FR-10, AD-3), never
-- fuzzy-matched, and never when it merely duplicates the official name.
--
-- Table names here are the LEGACY ones on purpose: a migration runs against
-- the schema of its own point in history, and the t1b sweep (0060) renames
-- the tables and carries these columns along. 0050/0051 are applied to the
-- live database already and stay byte-identical.

ALTER TABLE deputado ADD COLUMN short_name text NULL,
                    ADD COLUMN short_name_norm text NULL,
                    ADD COLUMN short_name_source text NULL; -- which export stated it (audit)

CREATE INDEX deputado_short_name_norm_idx ON deputado (short_name_norm);

-- Which key resolved a recorded diverger: a parliamentary-name match is a
-- weaker key than a full-name match, so every divergence row states it
-- (machine-readable identity audit; internal, never in a response).
ALTER TABLE voto ADD COLUMN name_key text NOT NULL DEFAULT 'full_name'
    CHECK (name_key IN ('full_name', 'parliamentary_name'));
