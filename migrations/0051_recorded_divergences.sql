-- t5-ingestion-current, tech-lead ruling A4: the AR `detalhe` HTML names the
-- individuals who voted apart from their group. These columns store exactly
-- those recorded ballots (never expanded group tallies) and the per-dataset
-- granularity report the completeness claim depends on.
-- Append-only; 0050-0099 reserved for ingestion. `voto`/`ingestion_freshness`
-- are t1's legacy table names, referenced as-is (the t1b sweep renames them).

ALTER TABLE voto ADD COLUMN vote_source text NOT NULL DEFAULT 'roll_call'
    CHECK (vote_source IN ('roll_call', 'recorded_divergence'));

-- Printed fragment + label, e.g. 'Maria Silva (PS) under "Votos contra"'.
-- Internal audit column (FR-10): no api/ surface reads it.
ALTER TABLE voto ADD COLUMN provenance text NULL;

-- Granularity per (dataset, legislature); row_count keeps its primary-entity
-- meaning (t6 and /meta depend on it). Written inside the dataset transaction.
ALTER TABLE ingestion_freshness ADD COLUMN row_count_detail jsonb NULL;
