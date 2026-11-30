-- Short invitation codes ("KQ7M-2XPA") a member types in ChoirBird instead
-- of opening the link. Stored as SHA-256 hashes only, like every secret.
ALTER TABLE invites ADD COLUMN code_hash TEXT;
CREATE UNIQUE INDEX invites_code ON invites(code_hash);
