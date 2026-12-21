-- Worker machines that take plugins' heavy jobs. Each has a key of its own, good for the jobs of the plugins that
-- picked it and nothing else.
CREATE TABLE workers (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL,
  hash TEXT NOT NULL UNIQUE,
  created_at INTEGER NOT NULL,
  seen_at INTEGER
) STRICT;
-- The worker machines a plugin's jobs may go to.
CREATE TABLE plugin_workers (
  plugin TEXT NOT NULL REFERENCES plugins(id) ON DELETE CASCADE,
  worker INTEGER NOT NULL REFERENCES workers(id) ON DELETE CASCADE,
  PRIMARY KEY (plugin, worker)
) STRICT, WITHOUT ROWID;
CREATE INDEX plugin_workers_worker ON plugin_workers (worker);
-- A job a worker took: the token it shows for it, and until when it holds it. A lease that runs out gives the job back.
CREATE TABLE job_leases (
  job_id INTEGER PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
  worker_id INTEGER NOT NULL REFERENCES workers(id) ON DELETE CASCADE,
  token TEXT NOT NULL UNIQUE,
  until INTEGER NOT NULL,
  done REAL NOT NULL DEFAULT 0,
  since INTEGER NOT NULL,
  -- Its kind, and what the kind needs to take the result, such as the photo and settings it was taken with.
  kind TEXT NOT NULL, ctx TEXT NOT NULL CHECK (json_valid(ctx)),
  -- The files a job may read, by name: a worker gets these and nothing else.
  files TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(files))
) STRICT;
-- Where a plugin's jobs run: only here, only on its workers, or on a worker when one is about and here otherwise.
ALTER TABLE plugins ADD COLUMN place TEXT NOT NULL DEFAULT 'here' CHECK (place IN ('here','away','either'));
