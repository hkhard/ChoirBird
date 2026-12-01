-- COND-16: sign in by email (magic link or 6-digit code), one API key per
-- device, per-device Ed25519 signing keys, and score admins (3 seats per
-- account). Additive, and nobody is signed out: every existing conductor
-- gets one device row carrying its current key hash and signing key.
CREATE TABLE devices (
  id TEXT PRIMARY KEY,
  conductor_id TEXT NOT NULL REFERENCES conductors(id),
  email TEXT NOT NULL,             -- who signed in on it (the owner or a score admin), lower case
  name TEXT NOT NULL,
  public_key TEXT NOT NULL,        -- this device's Ed25519 set-signing key (base64url)
  key_hash TEXT NOT NULL UNIQUE,   -- SHA-256 of the device's API key
  created INTEGER NOT NULL,
  last_seen INTEGER,
  revoked INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX devices_conductor ON devices (conductor_id);

INSERT INTO devices (id, conductor_id, email, name, public_key, key_hash, created, last_seen, revoked)
SELECT id, id, lower(email), 'Mac', public_key, key_hash, created, NULL, 0 FROM conductors;

-- The API key now lives on the device row only, so revoking a device ends
-- it. (key_hash is UNIQUE NOT NULL, so it keeps a value no key hashes to.)
UPDATE conductors SET key_hash = 'device:' || id;

-- One sign-in request: a link token and a 6-digit code, both hashed.
CREATE TABLE auth_requests (
  id TEXT PRIMARY KEY,
  email TEXT NOT NULL,             -- lower case
  device_name TEXT NOT NULL,
  device_pubkey TEXT NOT NULL,     -- '' = any device may use it (checkout link)
  token_hash TEXT NOT NULL UNIQUE,
  code_hash TEXT NOT NULL,         -- SHA-256 of "<id>:<code>"
  ip_hash TEXT NOT NULL,
  source TEXT NOT NULL,            -- 'mail' | 'checkout'
  expires INTEGER NOT NULL,
  used INTEGER NOT NULL DEFAULT 0,
  failures INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL
);
CREATE INDEX auth_requests_email ON auth_requests (email, created);
CREATE INDEX auth_requests_ip ON auth_requests (ip_hash, created);

-- Score admins: other emails the owner lets publish to the same choirs.
CREATE TABLE score_admins (
  conductor_id TEXT NOT NULL REFERENCES conductors(id),
  email TEXT NOT NULL,             -- lower case
  added INTEGER NOT NULL,
  PRIMARY KEY (conductor_id, email)
);
CREATE INDEX score_admins_email ON score_admins (email);
