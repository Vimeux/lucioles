-- Station search: accent- and case-insensitive, "saint" = "st", punctuation ignored.

CREATE EXTENSION IF NOT EXISTS unaccent;
CREATE EXTENSION IF NOT EXISTS pg_trgm;

-- Normalised form used both for the stored names and for the typed query:
--   "Saint-Étienne Châteaucreux" -> "st etienne chateaucreux"
-- IMMUTABLE so it can feed a generated column and an index (the unaccent dictionary is fixed).
CREATE FUNCTION normalize_station_name(input text) RETURNS text
LANGUAGE sql IMMUTABLE PARALLEL SAFE STRICT
AS $$
    SELECT trim(regexp_replace(
        regexp_replace(
            regexp_replace(
                lower(public.unaccent('public.unaccent'::regdictionary, input)),
                '[^a-z0-9]+', ' ', 'g'),
            '\msainte\M', 'ste', 'g'),
        '\msaint\M', 'st', 'g'))
$$;

ALTER TABLE stations
    ADD COLUMN search_name text GENERATED ALWAYS AS (normalize_station_name(name)) STORED;

CREATE INDEX stations_search_name_trgm_idx ON stations USING gin (search_name gin_trgm_ops);
