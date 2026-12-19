-- Initial schema of Lucioles. See CLAUDE.md, "Modèle de données".
-- Rules: prices in cents (integer), dates in timestamptz, GiST index on every geometry column.

CREATE EXTENSION IF NOT EXISTS postgis;

-- Train stations and bus stops, imported (source = 'trainline') or added by hand (source = 'manual').
CREATE TABLE stations (
    id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name           text NOT NULL,
    uic_code       text,
    country        text CHECK (country ~ '^[A-Z]{2}$'),
    kind           text NOT NULL CHECK (kind IN ('train', 'bus')),
    position       geography(Point, 4326) NOT NULL,
    -- IANA time zone (Europe/Paris): times are displayed in the zone of the station.
    time_zone      text,
    is_main        boolean NOT NULL DEFAULT false,
    is_suggestable boolean NOT NULL DEFAULT true,
    source         text NOT NULL,
    -- Id of the station in its source (Trainline id); NULL for manual stations.
    source_ref     text,
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now(),
    UNIQUE (source, source_ref)
);
CREATE INDEX stations_position_idx ON stations USING gist (position);
CREATE INDEX stations_uic_code_idx ON stations (uic_code);

-- A journey groups one or more trips (connections, round trips, a weekend).
CREATE TABLE journeys (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    title       text NOT NULL,
    started_on  date,
    note        text,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- A trip: one leg between two stations. All stats are computed from trips.
CREATE TABLE trips (
    id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    journey_id       bigint REFERENCES journeys (id) ON DELETE SET NULL,
    from_station_id  bigint NOT NULL REFERENCES stations (id),
    to_station_id    bigint NOT NULL REFERENCES stations (id),
    departed_at      timestamptz NOT NULL,
    arrived_at       timestamptz,
    mode             text NOT NULL CHECK (mode IN ('train', 'bus')),
    -- TGV, TER, Ouigo, Intercités, nuit, étranger…
    train_type       text,
    operator         text,
    number           text,
    price_cents      integer CHECK (price_cents >= 0),
    distance_km      double precision CHECK (distance_km >= 0),
    -- Straight line between the two stations until a real track exists.
    track            geography(LineString, 4326),
    track_source     text NOT NULL DEFAULT 'straight'
                     CHECK (track_source IN ('straight', 'routed', 'transitous')),
    note             text,
    created_at       timestamptz NOT NULL DEFAULT now(),
    updated_at       timestamptz NOT NULL DEFAULT now(),
    CHECK (arrived_at IS NULL OR arrived_at >= departed_at)
);
CREATE INDEX trips_departed_at_idx ON trips (departed_at);
CREATE INDEX trips_journey_id_idx ON trips (journey_id);
CREATE INDEX trips_from_station_id_idx ON trips (from_station_id);
CREATE INDEX trips_to_station_id_idx ON trips (to_station_id);
CREATE INDEX trips_track_idx ON trips USING gist (track);

-- Compressed photos stored on the server disk (PHOTOS_DIR). A trip with photos cannot be deleted
-- until its photos are removed (no silent data loss).
CREATE TABLE photos (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    trip_id     bigint NOT NULL REFERENCES trips (id) ON DELETE RESTRICT,
    file_path   text NOT NULL UNIQUE,
    caption     text,
    taken_at    timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX photos_trip_id_idx ON photos (trip_id);

-- Booking confirmations read from Gmail: avoids importing the same email twice and keeps failures.
CREATE TABLE imports (
    id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    source      text NOT NULL CHECK (source IN ('sncf', 'ouigo', 'trainline')),
    message_id  text NOT NULL UNIQUE,
    status      text NOT NULL CHECK (status IN ('pending', 'imported', 'ignored', 'failed')),
    error       text,
    trip_id     bigint REFERENCES trips (id) ON DELETE SET NULL,
    created_at  timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now()
);

-- Unlocked badges; the rules live in the code.
CREATE TABLE badges (
    id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    code         text NOT NULL UNIQUE,
    unlocked_at  timestamptz NOT NULL DEFAULT now()
);

-- Countries and regions with their outlines, to know which territories a track crosses.
CREATE TABLE territories (
    id    bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    kind  text NOT NULL CHECK (kind IN ('country', 'region')),
    code  text NOT NULL,
    name  text NOT NULL,
    geom  geography(MultiPolygon, 4326) NOT NULL,
    UNIQUE (kind, code)
);
CREATE INDEX territories_geom_idx ON territories USING gist (geom);
