CREATE TABLE IF NOT EXISTS folders(
  id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE,      -- relative to the library root, '' = root
  mtime_ns INTEGER NOT NULL DEFAULT 0);                    -- 0 = must be listed by the next scan
CREATE TABLE IF NOT EXISTS files(
  id INTEGER PRIMARY KEY, folder_id INTEGER NOT NULL REFERENCES folders(id), name TEXT NOT NULL,
  size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, inode INTEGER,
  duration REAL, video_codec TEXT, audio_codec TEXT, width INTEGER, height INTEGER,
  frame_rate REAL, bit_rate INTEGER, oshash TEXT, phash INTEGER,
  missing_since INTEGER, UNIQUE(folder_id, name));
CREATE INDEX IF NOT EXISTS files_size ON files(size);
CREATE INDEX IF NOT EXISTS files_missing ON files(missing_since) WHERE missing_since IS NOT NULL;

CREATE TABLE IF NOT EXISTS studios(id INTEGER PRIMARY KEY, name TEXT NOT NULL, parent_id INTEGER);
CREATE TABLE IF NOT EXISTS performers(id INTEGER PRIMARY KEY, name TEXT NOT NULL, disambiguation TEXT,
  gender TEXT, favorite INTEGER NOT NULL DEFAULT 0, rating INTEGER);
CREATE TABLE IF NOT EXISTS tags(id INTEGER PRIMARY KEY, name TEXT NOT NULL, favorite INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS tag_parents(parent_id INTEGER, child_id INTEGER, PRIMARY KEY(parent_id,child_id)) WITHOUT ROWID;

-- Columns the grid filters or sorts on live here, so most queries are one scan of a narrow table.
CREATE TABLE IF NOT EXISTS scenes(
  id INTEGER PRIMARY KEY, title TEXT, date TEXT, rating INTEGER, studio_id INTEGER, organized INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, play_count INTEGER NOT NULL DEFAULT 0, last_played INTEGER, o_count INTEGER NOT NULL DEFAULT 0,
  file_id INTEGER REFERENCES files(id), cover TEXT,
  duration REAL, height INTEGER, size INTEGER, path TEXT, marker_count INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS scenes_studio ON scenes(studio_id);
CREATE INDEX IF NOT EXISTS scenes_file ON scenes(file_id);
CREATE TABLE IF NOT EXISTS scene_details(scene_id INTEGER PRIMARY KEY, details TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS scene_files(scene_id INTEGER, file_id INTEGER, PRIMARY KEY(scene_id,file_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS scene_files_file ON scene_files(file_id);
CREATE TABLE IF NOT EXISTS scene_tags(scene_id INTEGER, tag_id INTEGER, PRIMARY KEY(scene_id,tag_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS scene_tags_tag ON scene_tags(tag_id, scene_id);
CREATE TABLE IF NOT EXISTS scene_performers(scene_id INTEGER, performer_id INTEGER, PRIMARY KEY(scene_id,performer_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS scene_performers_p ON scene_performers(performer_id, scene_id);
CREATE TABLE IF NOT EXISTS markers(id INTEGER PRIMARY KEY, scene_id INTEGER NOT NULL, title TEXT, seconds REAL NOT NULL,
  end_seconds REAL, tag_id INTEGER);
CREATE INDEX IF NOT EXISTS markers_scene ON markers(scene_id, seconds);
CREATE VIRTUAL TABLE IF NOT EXISTS scenes_fts USING fts5(title, performers, studio, path, details,
  tokenize='unicode61 remove_diacritics 2', prefix='2 3');

CREATE TABLE IF NOT EXISTS jobs(
  id INTEGER PRIMARY KEY, kind TEXT NOT NULL, owner TEXT NOT NULL, lane TEXT NOT NULL,
  priority INTEGER NOT NULL, state TEXT NOT NULL,          -- queued running done failed cancelled
  dedupe TEXT, payload TEXT NOT NULL DEFAULT 'null', checkpoint TEXT, progress REAL, message TEXT, error TEXT,
  attempts INTEGER NOT NULL DEFAULT 0, cancel INTEGER NOT NULL DEFAULT 0,
  worker TEXT, lease_until INTEGER, run_after INTEGER NOT NULL DEFAULT 0,
  created_at INTEGER NOT NULL, started_at INTEGER, finished_at INTEGER);
CREATE INDEX IF NOT EXISTS jobs_queue ON jobs(lane, priority DESC, id) WHERE state='queued';
CREATE INDEX IF NOT EXISTS jobs_running ON jobs(lane) WHERE state='running';
CREATE INDEX IF NOT EXISTS jobs_state ON jobs(state, finished_at);
CREATE UNIQUE INDEX IF NOT EXISTS jobs_dedupe ON jobs(owner, kind, dedupe) WHERE dedupe IS NOT NULL AND state IN ('queued','running');
-- Finished bulk items are counted here instead of kept as rows.
CREATE TABLE IF NOT EXISTS job_counts(kind TEXT PRIMARY KEY, done INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS paused_kinds(kind TEXT PRIMARY KEY);

-- Which record on a metadata site (StashDB and similar) one of ours corresponds to.
CREATE TABLE IF NOT EXISTS external_ids(kind TEXT NOT NULL, endpoint TEXT NOT NULL, ext_id TEXT NOT NULL, local_id INTEGER NOT NULL,
  PRIMARY KEY(kind,endpoint,ext_id,local_id)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS external_ids_local ON external_ids(kind, local_id);
CREATE TABLE IF NOT EXISTS tag_aliases(alias TEXT NOT NULL COLLATE NOCASE, tag_id INTEGER NOT NULL, PRIMARY KEY(alias,tag_id)) WITHOUT ROWID;
-- Where a value came from. Automation only fills empty fields, and leaves a record here when it does.
CREATE TABLE IF NOT EXISTS scene_sources(scene_id INTEGER, field TEXT, source TEXT NOT NULL, PRIMARY KEY(scene_id,field)) WITHOUT ROWID;
-- state: pending, matched, unsure (found something, but not certain enough to apply) or none
CREATE TABLE IF NOT EXISTS lookups(scene_id INTEGER PRIMARY KEY, state TEXT NOT NULL, ext_id TEXT, note TEXT, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS lookups_pending ON lookups(scene_id) WHERE state='pending';
