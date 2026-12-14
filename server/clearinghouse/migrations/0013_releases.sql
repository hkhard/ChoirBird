-- COND-25: ConductorBird for Mac updates itself. One row per published
-- build; tools/release_mac.sh adds them with `wrangler d1 execute`. The
-- version is also split into numbers so 0.1.10 sorts after 0.1.9.
CREATE TABLE releases (
  app TEXT NOT NULL,
  target TEXT NOT NULL,
  arch TEXT NOT NULL,
  version TEXT NOT NULL,
  major INTEGER NOT NULL,
  minor INTEGER NOT NULL,
  patch INTEGER NOT NULL,
  url TEXT NOT NULL,
  signature TEXT NOT NULL,
  notes_en TEXT NOT NULL DEFAULT '',
  notes_sv TEXT NOT NULL DEFAULT '',
  pub_date TEXT NOT NULL,
  PRIMARY KEY (app, target, arch, version)
);
