-- Old trips are sometimes known by their date only. departed_at then holds noon (local time of the
-- departure station) and departure_time_known is false; the arrival is unknown too.
ALTER TABLE trips
    ADD COLUMN departure_time_known boolean NOT NULL DEFAULT true,
    ADD CONSTRAINT trips_unknown_time_has_no_arrival
        CHECK (departure_time_known OR arrived_at IS NULL),
    ADD CONSTRAINT trips_distinct_stations CHECK (from_station_id <> to_station_id);
