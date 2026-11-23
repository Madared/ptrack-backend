-- t1-schema-domain: search/filter indexes (tech-lead decision 1).
-- pg_trgm verified available on this box (PostgreSQL 15 apt install); GIN/trgm
-- backs the escaped LIKE '%...%' substring search on *_norm columns (FR-29/30).
-- mandato(deputado_id) and voto(votacao_id) from the spec index list are
-- deliberately NOT created: both are leading columns of their table's PK, so
-- the PK index already serves those lookups.

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE INDEX mandato_legislatura_id_idx ON mandato (legislatura_id);
CREATE INDEX mandato_partido_id_idx ON mandato (partido_id);

CREATE INDEX iniciativa_legislatura_id_idx ON iniciativa (legislatura_id);
CREATE INDEX iniciativa_tipo_idx ON iniciativa (tipo);
CREATE INDEX iniciativa_estado_idx ON iniciativa (estado);
CREATE INDEX iniciativa_last_event_date_idx ON iniciativa (last_event_date DESC NULLS LAST);
CREATE INDEX iniciativa_title_norm_trgm_idx ON iniciativa USING gin (title_norm gin_trgm_ops);
CREATE INDEX iniciativa_number_norm_trgm_idx ON iniciativa USING gin (number_norm gin_trgm_ops);

CREATE INDEX deputado_name_norm_trgm_idx ON deputado USING gin (name_norm gin_trgm_ops);

CREATE INDEX voto_deputado_id_idx ON voto (deputado_id);
CREATE INDEX votacao_iniciativa_date_idx ON votacao (iniciativa_id, vote_date DESC);

CREATE INDEX raw_fetch_lookup_idx ON raw_fetch (dataset, legislatura_id, fetched_at DESC);
