-- COND-20: which peer-to-peer devices (iroh endpoint ids) belong to a choir,
-- and whose they are (a member, or a conductor's device). A device serves a
-- choir's sets only to these devices; the relay forwards only for them.
CREATE TABLE choir_endpoints (
  choir_id TEXT NOT NULL,
  endpoint TEXT NOT NULL,      -- iroh endpoint id (64 hex)
  kind TEXT NOT NULL,          -- 'member' | 'device' (a conductor's device)
  owner TEXT NOT NULL,         -- members.id or devices.id
  updated INTEGER NOT NULL,
  PRIMARY KEY (choir_id, endpoint)
);
CREATE INDEX choir_endpoints_endpoint ON choir_endpoints (endpoint);
