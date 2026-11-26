-- t8-quality-check, FR-28: the audit trail of the vote cross-check against an
-- independent source. New table ONLY (STYLE.md rev 5: migrations are append-only;
-- 0100+ is t8's reserved range).
--
-- Identifiers are English (`legislature_id`, `roll_call_id`) because STYLE.md rev 5
-- "Language of code" overrides the Portuguese column names the t8 spec prints —
-- only t1b (migration 0060) may carry legacy names forward, and this object is new.
--
-- Audit-only (AD-4, NFR-8): nothing under `src/api/` selects this table, and no
-- serving path writes it; `quality_check` (src/bin) is its only writer. It stores
-- aggregate tallies plus the spot-checked names already published by `ballots`
-- joined to `deputies` (NFR-3: no personal-data expansion).

CREATE TABLE data_quality_check (
    id             bigserial PRIMARY KEY,
    legislature_id text NOT NULL,
    roll_call_id   text NOT NULL,
    -- Our side of one check: counts, the five-value vocabulary and the
    -- spot-checked ballots with their ballot_kind / name_key (A4 §8).
    our_summary    jsonb NOT NULL,
    source_name    text NOT NULL,
    -- The independent record this verdict was measured against (auditable).
    source_url     text NOT NULL,
    checked_at     timestamptz NOT NULL DEFAULT now(),
    status         text NOT NULL CHECK (status IN ('pass', 'mismatch', 'not_covered',
                                                  'no_data', 'source_unavailable',
                                                  'parse_error')),
    -- Discrepancy lines / failure reason; `NULL` on a clean pass.
    detail         text NULL
);

-- The 24 h reuse lookup (NFR-9): newest row for one legislature.
CREATE INDEX data_quality_check_legislature_checked_idx
    ON data_quality_check (legislature_id, checked_at DESC);
