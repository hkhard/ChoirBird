-- COND-14: Lemon Squeezy subscriptions and the 90-day trial (source 'trial').
-- Additive only. A trial is given once per email: the row stays after it ends.
ALTER TABLE entitlements ADD COLUMN ls_subscription TEXT;   -- Lemon Squeezy subscription id
ALTER TABLE entitlements ADD COLUMN ls_status TEXT;         -- active | on_trial | past_due | cancelled | expired | ...
ALTER TABLE entitlements ADD COLUMN period TEXT;            -- 'monthly' | 'yearly'
ALTER TABLE entitlements ADD COLUMN portal_url TEXT;        -- Lemon Squeezy customer portal
ALTER TABLE entitlements ADD COLUMN trial_used INTEGER NOT NULL DEFAULT 0;
