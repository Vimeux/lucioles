-- Trips read from ticket mails wait here until the user accepts or ignores them.
-- A mail can hold several trips; any carrier can be a source.
ALTER TABLE imports DROP CONSTRAINT imports_source_check;
ALTER TABLE imports DROP CONSTRAINT imports_message_id_key;
ALTER TABLE imports DROP CONSTRAINT imports_status_check;
ALTER TABLE imports
    DROP COLUMN error,
    ADD CONSTRAINT imports_source_check CHECK (source <> ''),
    ADD CONSTRAINT imports_status_check CHECK (status IN ('pending', 'imported', 'ignored')),
    -- Rank of the trip in the mail.
    ADD COLUMN position integer NOT NULL DEFAULT 0,
    -- Same fields as the trip form, stations already resolved.
    ADD COLUMN proposal jsonb NOT NULL,
    -- Journey offered to group trips, created when its first trip is accepted.
    ADD COLUMN journey_title text,
    -- What the user should check (French).
    ADD COLUMN warning text,
    ADD CONSTRAINT imports_message_position_key UNIQUE (message_id, position);
CREATE INDEX imports_pending_idx ON imports (id) WHERE status = 'pending';
