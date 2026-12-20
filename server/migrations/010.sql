-- A job still has an identity after it leaves the queue and appears in Recent work.
CREATE TABLE jobs_with_ids (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  kind TEXT NOT NULL, item INTEGER NOT NULL DEFAULT 0,
  options TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(options)),
  priority INTEGER NOT NULL DEFAULT 50,
  state TEXT NOT NULL DEFAULT 'waiting' CHECK (state IN ('waiting','running','failed')),
  attempts INTEGER NOT NULL DEFAULT 0, run_after INTEGER NOT NULL DEFAULT 0, error TEXT,
  created_at INTEGER NOT NULL
) STRICT;
INSERT INTO jobs_with_ids SELECT * FROM jobs;
DROP TABLE jobs;
ALTER TABLE jobs_with_ids RENAME TO jobs;
CREATE UNIQUE INDEX jobs_once ON jobs (kind, item, options) WHERE state='waiting';
CREATE INDEX jobs_next ON jobs (state, kind, priority DESC, id);
