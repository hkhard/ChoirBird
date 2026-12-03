-- COND-20: wake-up pushes. One push token per device (iroh endpoint) and
-- choir; the server nudges providers of a set when a member cannot reach
-- them. A push carries ids only, never score content.
CREATE TABLE push_tokens (
  choir_id TEXT NOT NULL,
  endpoint TEXT NOT NULL,      -- iroh endpoint id (64 hex)
  platform TEXT NOT NULL,      -- 'apns' | 'apns-sandbox' | 'fcm'
  token TEXT NOT NULL,
  updated INTEGER NOT NULL,
  woken INTEGER NOT NULL DEFAULT 0, -- last wake-up push sent (unix s)
  PRIMARY KEY (choir_id, endpoint)
);
