-- COND-17: 30-day grace after the first purchase. Cancelling inside it
-- ends the plan at once with a full refund, or keeps it with 25% back
-- (offered once). After it, cancelling ends the plan at the period end.
ALTER TABLE entitlements ADD COLUMN grace_until INTEGER;          -- unix seconds, set once at the first paid checkout
ALTER TABLE entitlements ADD COLUMN retention_used INTEGER NOT NULL DEFAULT 0;
