-- Work in the background. Finished work is removed; what scans found stays in "scans" for a while.
CREATE TABLE jobs (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL, item INTEGER NOT NULL DEFAULT 0,  -- the file or scene it is about, 0 for none
  options TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(options)),
  priority INTEGER NOT NULL DEFAULT 50,
  state TEXT NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting','running','failed')),
  attempts INTEGER NOT NULL DEFAULT 0, run_after INTEGER NOT NULL DEFAULT 0, error TEXT,
  created_at INTEGER NOT NULL
) STRICT;
-- Asking for the same again while it still waits changes nothing.
CREATE UNIQUE INDEX jobs_once ON jobs (kind, item, options) WHERE state='waiting';
CREATE INDEX jobs_next ON jobs (state, kind, priority DESC, id);
CREATE TABLE scans (
  id INTEGER PRIMARY KEY,
  mode TEXT NOT NULL, started_at INTEGER NOT NULL, took_ms INTEGER NOT NULL,
  found TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(found)), error TEXT
) STRICT;
CREATE INDEX files_missing ON files (missing_since) WHERE missing_since IS NOT NULL;
-- A library that came from Stash may hold files Stash was told to skip, which its database doesn't mention.
-- So nothing is looked for until someone has seen that setting.
INSERT INTO server_settings SELECT 'check','"never"' WHERE EXISTS (SELECT 1 FROM roots);
