-- COND-10: seconds per rehearsal code (30, 60 or 180), chosen by the conductor.
ALTER TABLE choirs ADD COLUMN code_step INTEGER NOT NULL DEFAULT 30;
-- COND-11: members who joined with the room's QR pass, not a personal invite.
ALTER TABLE members ADD COLUMN via TEXT NOT NULL DEFAULT 'invite';
