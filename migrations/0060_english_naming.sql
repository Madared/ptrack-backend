-- t1b-english-naming — the one dedicated rename sweep
-- (docs/specs/backend-v0/t1b-english-naming.md Part 1; `.pi/STYLE.md` rev 5,
-- "Language of code": rename-never-bundled — this is the ONLY place merged
-- Portuguese SQL identifiers ever change).
--
-- Rename-only: no CREATE, no DROP, no data UPDATE, no type change. Every row
-- survives: `SELECT count(*)` per renamed table is identical immediately
-- before and after this migration runs.
--
-- Mechanism: table renames first (Postgres carries every FK and index
-- DEFINITION along with them), then column renames (carried into the CHECK
-- and PK definitions the same way), then the index and FK/CHECK constraint
-- LABELS, which Postgres does not rename automatically. Renaming a
-- PRIMARY KEY / UNIQUE index also renames the constraint behind it, so those
-- are named once here and the FK/CHECK labels follow in section 4.
--
-- Already-English objects stay untouched: `party_block_votes`, `raw_fetch`,
-- `ingestion_freshness`, `author`, and the columns name_norm / title_norm /
-- number_norm / vote_date / party_acronym / member_count / vote_source /
-- provenance / name_key / short_name* / row_count / row_count_detail /
-- source_url. `tipo`, `estado` and `descricao` are published response field
-- names (API_CONTRACT §5.6/§5.7): frozen contract data, not identifiers to
-- anglicize (t1b rule 2).
--
-- Range 0060 is reserved for this sweep (0050-0059 t5, 0061-0099 t6, 0100+ t8).

-- 1. Tables -----------------------------------------------------------------
ALTER TABLE legislatura RENAME TO legislatures;
ALTER TABLE partido RENAME TO parties;
ALTER TABLE deputado RENAME TO deputies;
ALTER TABLE mandato RENAME TO mandates;
ALTER TABLE iniciativa RENAME TO initiatives;
ALTER TABLE iniciativa_event RENAME TO initiative_events;
ALTER TABLE votacao RENAME TO roll_calls;
ALTER TABLE voto RENAME TO ballots;

-- 2. Columns ----------------------------------------------------------------
ALTER TABLE mandates RENAME COLUMN deputado_id TO deputy_id;
ALTER TABLE mandates RENAME COLUMN legislatura_id TO legislature_id;
ALTER TABLE mandates RENAME COLUMN partido_id TO party_id;
ALTER TABLE initiatives RENAME COLUMN legislatura_id TO legislature_id;
ALTER TABLE author RENAME COLUMN iniciativa_id TO initiative_id;
ALTER TABLE initiative_events RENAME COLUMN iniciativa_id TO initiative_id;
ALTER TABLE roll_calls RENAME COLUMN iniciativa_id TO initiative_id;
ALTER TABLE roll_calls RENAME COLUMN legislatura_id TO legislature_id;
ALTER TABLE ballots RENAME COLUMN votacao_id TO roll_call_id;
ALTER TABLE ballots RENAME COLUMN deputado_id TO deputy_id;
ALTER TABLE raw_fetch RENAME COLUMN legislatura_id TO legislature_id;

-- 3. Indexes (each rename also renames the constraint the index backs) ------
ALTER INDEX deputado_pkey RENAME TO deputies_pkey;
ALTER INDEX deputado_name_norm_trgm_idx RENAME TO deputies_name_norm_trgm_idx;
ALTER INDEX deputado_short_name_norm_idx RENAME TO deputies_short_name_norm_idx;
ALTER INDEX legislatura_pkey RENAME TO legislatures_pkey;
ALTER INDEX legislatura_number_key RENAME TO legislatures_number_key;
ALTER INDEX partido_pkey RENAME TO parties_pkey;
ALTER INDEX mandato_pkey RENAME TO mandates_pkey;
ALTER INDEX mandato_legislatura_id_idx RENAME TO mandates_legislature_id_idx;
ALTER INDEX mandato_partido_id_idx RENAME TO mandates_party_id_idx;
ALTER INDEX iniciativa_pkey RENAME TO initiatives_pkey;
ALTER INDEX iniciativa_legislatura_id_idx RENAME TO initiatives_legislature_id_idx;
ALTER INDEX iniciativa_tipo_idx RENAME TO initiatives_tipo_idx;
ALTER INDEX iniciativa_estado_idx RENAME TO initiatives_estado_idx;
ALTER INDEX iniciativa_last_event_date_idx RENAME TO initiatives_last_event_date_idx;
ALTER INDEX iniciativa_title_norm_trgm_idx RENAME TO initiatives_title_norm_trgm_idx;
ALTER INDEX iniciativa_number_norm_trgm_idx RENAME TO initiatives_number_norm_trgm_idx;
ALTER INDEX iniciativa_event_pkey RENAME TO initiative_events_pkey;
ALTER INDEX votacao_pkey RENAME TO roll_calls_pkey;
ALTER INDEX votacao_iniciativa_date_idx RENAME TO roll_calls_initiative_date_idx;
ALTER INDEX votacao_publication_idx RENAME TO roll_calls_publication_idx;
ALTER INDEX voto_pkey RENAME TO ballots_pkey;
ALTER INDEX voto_deputado_id_idx RENAME TO ballots_deputy_id_idx;

-- 4. Foreign-key and CHECK constraint labels --------------------------------
ALTER TABLE author RENAME CONSTRAINT author_iniciativa_id_fkey TO author_initiative_id_fkey;
ALTER TABLE mandates RENAME CONSTRAINT mandato_deputado_id_fkey TO mandates_deputy_id_fkey;
ALTER TABLE mandates RENAME CONSTRAINT mandato_legislatura_id_fkey TO mandates_legislature_id_fkey;
ALTER TABLE mandates RENAME CONSTRAINT mandato_partido_id_fkey TO mandates_party_id_fkey;
ALTER TABLE initiatives RENAME CONSTRAINT iniciativa_legislatura_id_fkey TO initiatives_legislature_id_fkey;
ALTER TABLE initiative_events RENAME CONSTRAINT iniciativa_event_iniciativa_id_fkey TO initiative_events_initiative_id_fkey;
ALTER TABLE roll_calls RENAME CONSTRAINT votacao_iniciativa_id_fkey TO roll_calls_initiative_id_fkey;
ALTER TABLE roll_calls RENAME CONSTRAINT votacao_legislatura_id_fkey TO roll_calls_legislature_id_fkey;
ALTER TABLE ballots RENAME CONSTRAINT voto_deputado_id_fkey TO ballots_deputy_id_fkey;
ALTER TABLE ballots RENAME CONSTRAINT voto_votacao_id_fkey TO ballots_roll_call_id_fkey;
ALTER TABLE ballots RENAME CONSTRAINT voto_check TO ballots_other_vote_needs_raw_vote_check;
ALTER TABLE ballots RENAME CONSTRAINT voto_vote_check TO ballots_vote_check;
ALTER TABLE ballots RENAME CONSTRAINT voto_vote_source_check TO ballots_vote_source_check;
ALTER TABLE ballots RENAME CONSTRAINT voto_name_key_check TO ballots_name_key_check;
