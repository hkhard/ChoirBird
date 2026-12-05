-- COND-21: a conductor's rename or delete of a published set reaches the
-- members as a change signed by the conductor (members verify it; the
-- server only stores it). A deleted set stays as a tombstone so a member
-- who was offline still removes it.
ALTER TABLE sets ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0;
ALTER TABLE sets ADD COLUMN change TEXT;
ALTER TABLE sets ADD COLUMN change_version INTEGER NOT NULL DEFAULT 0;
