-- COND-20: peer-to-peer set sharing. The server keeps only metadata:
-- the BLAKE3 hash of each set bundle and which devices (iroh endpoint ids)
-- have it. Score bytes are never stored for announced sets (copyright).
ALTER TABLE sets ADD COLUMN blake3 TEXT;
CREATE TABLE set_providers (
  choir_id TEXT NOT NULL,
  set_id TEXT NOT NULL,
  endpoint TEXT NOT NULL,      -- iroh endpoint id (64 hex)
  blake3 TEXT NOT NULL,        -- the version this device has
  updated INTEGER NOT NULL,
  PRIMARY KEY (choir_id, set_id, endpoint)
);
