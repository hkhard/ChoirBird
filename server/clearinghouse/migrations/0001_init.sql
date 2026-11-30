-- ChoirBird clearinghouse schema (docs/conductorbird.md). Secrets are stored as SHA-256 hashes only.
CREATE TABLE conductors (
  id TEXT PRIMARY KEY,
  name TEXT NOT NULL,
  email TEXT NOT NULL,
  public_key TEXT NOT NULL,
  key_hash TEXT NOT NULL UNIQUE,
  created INTEGER NOT NULL
);

CREATE TABLE choirs (
  id TEXT PRIMARY KEY,
  conductor_id TEXT NOT NULL REFERENCES conductors(id),
  name TEXT NOT NULL,
  rehearsal_secret TEXT NOT NULL,
  created INTEGER NOT NULL
);
CREATE INDEX choirs_conductor ON choirs(conductor_id);

CREATE TABLE invites (
  id TEXT PRIMARY KEY,
  choir_id TEXT NOT NULL REFERENCES choirs(id),
  name TEXT NOT NULL,
  part TEXT NOT NULL,
  email TEXT NOT NULL,
  method TEXT NOT NULL CHECK (method IN ('password', 'code')),
  token_hash TEXT NOT NULL,
  password_salt TEXT,
  password_hash TEXT,
  expires INTEGER NOT NULL,
  used INTEGER NOT NULL DEFAULT 0,
  failures INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL
);
CREATE INDEX invites_choir ON invites(choir_id);

CREATE TABLE members (
  id TEXT PRIMARY KEY,
  choir_id TEXT NOT NULL REFERENCES choirs(id),
  name TEXT NOT NULL,
  part TEXT NOT NULL,
  device_name TEXT NOT NULL,
  key_hash TEXT NOT NULL UNIQUE,
  joined INTEGER NOT NULL,
  revoked INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX members_choir ON members(choir_id);

CREATE TABLE sets (
  choir_id TEXT NOT NULL REFERENCES choirs(id),
  id TEXT NOT NULL,
  name TEXT NOT NULL,
  version INTEGER NOT NULL,
  sha256 TEXT NOT NULL,
  size INTEGER NOT NULL,
  updated INTEGER NOT NULL,
  PRIMARY KEY (choir_id, id)
);
