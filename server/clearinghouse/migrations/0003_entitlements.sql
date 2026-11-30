-- Conductor plans. Registration needs either the operator's registration
-- code or a plan for the email: bought (App Store / Play, verified later;
-- simulated for now) or given by the operator. A plan makes one conductor
-- account (conductor_id is set when it is used).
CREATE TABLE entitlements (
  email TEXT PRIMARY KEY,          -- lower case
  plan TEXT NOT NULL,              -- 'conductor'
  source TEXT NOT NULL,            -- 'owner_free' | 'simulated' | later 'app_store' | 'play'
  expires INTEGER,                 -- unix seconds; NULL = never
  conductor_id TEXT,
  created INTEGER NOT NULL
);

-- The product owner's own account: free, forever (decision 2026-11-30).
INSERT INTO entitlements (email, plan, source, expires, conductor_id, created)
VALUES ('hans.hard@gmail.com', 'conductor', 'owner_free', NULL, NULL, CAST(strftime('%s','now') AS INTEGER));
