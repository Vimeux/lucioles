-- Answers of Transitous (train timetables), kept so that the same question is never asked twice.
-- Keys: 'departures:<station>:<date>:<mode>' (refreshed after a day) and 'run:<trip id>' (kept:
-- the track of a saved trip is cut from it). Only the fields used by the app are stored.
CREATE TABLE transitous_cache (
    key         text PRIMARY KEY,
    payload     jsonb NOT NULL,
    fetched_at  timestamptz NOT NULL DEFAULT now()
);
