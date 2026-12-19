-- Photos: size of the stored image, and an id chosen by the client for each upload, so that
-- retrying after a network failure never stores the same photo twice.
-- (The table is still empty: no screen could add a photo before this migration.)
ALTER TABLE photos
    ADD COLUMN width      integer NOT NULL CHECK (width > 0),
    ADD COLUMN height     integer NOT NULL CHECK (height > 0),
    ADD COLUMN size_bytes integer NOT NULL CHECK (size_bytes > 0),
    ADD COLUMN upload_id  text NOT NULL UNIQUE;
