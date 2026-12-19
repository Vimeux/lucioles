-- Countries and regions touched by each trip, computed from the track and kept.
ALTER TABLE territories ADD COLUMN country text NOT NULL;
CREATE INDEX territories_shape_idx ON territories USING gist ((geom::geometry));

-- Which version of the outlines is loaded (they come with the app).
CREATE TABLE data_versions (
    name     text PRIMARY KEY,
    version  text NOT NULL
);

CREATE TABLE trip_territories (
    trip_id       bigint NOT NULL REFERENCES trips (id) ON DELETE CASCADE,
    territory_id  bigint NOT NULL REFERENCES territories (id) ON DELETE CASCADE,
    -- Got on or off there; false: only crossed.
    visited       boolean NOT NULL,
    -- Part of the trip in this territory (0 to 1), among territories of the same kind.
    share         double precision NOT NULL,
    PRIMARY KEY (trip_id, territory_id)
);
CREATE INDEX trip_territories_territory_id_idx ON trip_territories (territory_id);

-- False: to compute again at the next reading.
ALTER TABLE trips ADD COLUMN territories_ready boolean NOT NULL DEFAULT false;

CREATE FUNCTION forget_trip_territories() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    NEW.territories_ready := false;
    RETURN NEW;
END $$;
CREATE TRIGGER trips_forget_territories
    BEFORE UPDATE OF from_station_id, to_station_id, track, track_source ON trips
    FOR EACH ROW EXECUTE FUNCTION forget_trip_territories();
