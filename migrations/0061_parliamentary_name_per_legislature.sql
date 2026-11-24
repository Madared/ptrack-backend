-- t6b-names-per-legislature, tech-lead ruling A6: the AR publishes
-- `DepNomeParlamentar` PER ROSTER - the same person is spelled differently in
-- two legislatures (measured in t6's live proof: the XVI backfill overwrote
-- the XVII-era spelling), so the parliamentary name belongs to the mandate,
-- not to the person. 0052's per-person columns are superseded here, exactly as
-- A4.1 ruling 1a pre-scripted ("the columns then move to a per-legislature
-- table in t6's range, not silently widened").
--
-- The DDL is A6 ruling 2 verbatim. It runs AFTER the 0060 rename sweep, so
-- every identifier is English-born from here on; 0050/0051/0052/0060 stay
-- byte-identical (sqlx checksum rule) - 0061 supersedes 0052, never edits it.
--
-- No data copy from the old columns (A6 R2.3): a surviving per-person value
-- cannot state which legislature published it, and A4.1 ruling 1b forbids
-- inventing per-legislature attribution. Every roster replace restates its own
-- rows; the gap until the next `deputados` replace is documented in
-- `docs/notes/vote-source-gap.md`, not patched with guesses.
--
-- The A4.1 ruling 1b equality rule survives as a NO-ROW rule (R2.4): the
-- writer never stores a short name whose `norm()` equals the person's
-- `name_norm`, so the second key never duplicates the first. `ballots` is
-- untouched (R2.6): historical rows keep their resolved `deputy_id` and
-- `name_key` verbatim.

CREATE TABLE deputy_parliamentary_names (
    deputy_id         text NOT NULL REFERENCES deputies(id) ON DELETE CASCADE,
    legislature_id    text NOT NULL REFERENCES legislatures(id),
    short_name        text NOT NULL,
    short_name_norm   text NOT NULL,
    short_name_source text NOT NULL,          -- which export stated it (A4.1 1a audit)
    PRIMARY KEY (deputy_id, legislature_id)
);
CREATE INDEX deputy_parliamentary_names_leg_norm_idx
    ON deputy_parliamentary_names (legislature_id, short_name_norm);

ALTER TABLE deputies DROP COLUMN short_name,
                   DROP COLUMN short_name_norm,
                   DROP COLUMN short_name_source;
