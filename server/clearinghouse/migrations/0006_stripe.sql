-- COND-15: Stripe Managed Payments replaces Lemon Squeezy (source 'stripe').
-- Additive only: the Lemon Squeezy columns of 0005 stay readable.
ALTER TABLE entitlements ADD COLUMN stripe_customer TEXT;            -- cus_...
ALTER TABLE entitlements ADD COLUMN stripe_subscription TEXT;        -- sub_...
ALTER TABLE entitlements ADD COLUMN stripe_status TEXT;              -- active | past_due | canceled | ...
ALTER TABLE entitlements ADD COLUMN cancel_at_period_end INTEGER NOT NULL DEFAULT 0;
ALTER TABLE entitlements ADD COLUMN stripe_event_at INTEGER;         -- created of the last applied subscription event
CREATE INDEX entitlements_stripe_customer ON entitlements (stripe_customer);

-- Webhook events already handled (Stripe retries and may send twice).
CREATE TABLE stripe_events (
  id TEXT PRIMARY KEY,             -- evt_...
  type TEXT NOT NULL,
  received INTEGER NOT NULL
);
