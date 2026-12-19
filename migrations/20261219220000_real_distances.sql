-- Real tracks and distances.
-- track_source: 'transitous' = the very run, found by its number; 'direct' = another direct train
-- of the same route; 'connection' = several trains; 'road' = coach route; 'straight' = none found,
-- the distance is then an estimate.
ALTER TABLE trips
    DROP CONSTRAINT trips_track_source_check,
    ADD CONSTRAINT trips_track_source_check CHECK (track_source IN
        ('straight', 'routed', 'transitous', 'direct', 'connection', 'road')),
    -- Distance typed by the user: wins over everything else.
    ADD COLUMN distance_manual_km double precision CHECK (distance_manual_km > 0),
    -- Last search that found no track (NULL: not searched yet).
    ADD COLUMN track_searched_at timestamptz;

-- Until now distance_km was the straight line for every trip. From now on: typed by the user, or
-- length of the track, or straight line times a detour factor (by family, in services/tracks.rs).
UPDATE trips SET distance_km = CASE
    WHEN track_source <> 'straight' THEN ST_Length(track) / 1000
    ELSE distance_km * 1.2 END;
