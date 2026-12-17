-- Alcova version 1, proposed. Checked by experiments/09-v1-schema/move.py with a real library.
-- Times are unix seconds. Dates are text of the precision that is known: 2019, 2019-04 or 2019-04-30.
-- "kind" is scene, performer, studio or tag; "item" is the id of one of those.

-- People and access ---------------------------------------------------------------------------

CREATE TABLE people (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL COLLATE NOCASE UNIQUE,
  password TEXT,                                   -- Argon2id; empty only while sign-in is off
  role TEXT NOT NULL CHECK (role IN ('admin','member')),
  can_edit INTEGER NOT NULL DEFAULT 0 CHECK (can_edit IN (0,1)),
  settings TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
  created_at INTEGER NOT NULL
) STRICT;
CREATE TABLE sessions (
  hash BLOB PRIMARY KEY,                           -- of the token; the token itself is never stored
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  device TEXT NOT NULL,
  created_at INTEGER NOT NULL, used_at INTEGER NOT NULL, expires_at INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TABLE api_keys (
  id INTEGER PRIMARY KEY,
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  name TEXT NOT NULL, hash BLOB NOT NULL UNIQUE,
  scope TEXT NOT NULL CHECK (scope IN ('read','edit','admin')),
  created_at INTEGER NOT NULL, used_at INTEGER, expires_at INTEGER
) STRICT;
CREATE TABLE libraries (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL UNIQUE,
  everyone INTEGER NOT NULL DEFAULT 1 CHECK (everyone IN (0,1)), -- else only library_people
  lookups INTEGER NOT NULL DEFAULT 1 CHECK (lookups IN (0,1))    -- may ask outside services
) STRICT;
CREATE TABLE library_people (
  library_id INTEGER NOT NULL REFERENCES libraries ON DELETE CASCADE,
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  PRIMARY KEY (library_id, person_id)
) STRICT, WITHOUT ROWID;

-- Files ---------------------------------------------------------------------------------------

CREATE TABLE roots (id INTEGER PRIMARY KEY, library_id INTEGER NOT NULL REFERENCES libraries, path TEXT NOT NULL UNIQUE) STRICT;
CREATE TABLE folders (
  id INTEGER PRIMARY KEY,
  root_id INTEGER NOT NULL REFERENCES roots ON DELETE CASCADE,
  path TEXT NOT NULL, mtime_ns INTEGER,
  UNIQUE (root_id, path)
) STRICT;
CREATE TABLE files (
  id INTEGER PRIMARY KEY,
  folder_id INTEGER NOT NULL REFERENCES folders ON DELETE CASCADE,
  name TEXT NOT NULL, size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL, inode INTEGER,
  added_at INTEGER NOT NULL, missing_since INTEGER,
  duration REAL, container TEXT, video_codec TEXT, audio_codec TEXT,
  width INTEGER, height INTEGER, frame_rate REAL, bit_rate INTEGER,
  UNIQUE (folder_id, name)
) STRICT;
CREATE TABLE fingerprints (
  file_id INTEGER NOT NULL REFERENCES files ON DELETE CASCADE,
  type TEXT NOT NULL, value TEXT NOT NULL,         -- oshash, phash, md5, or one a plugin adds
  PRIMARY KEY (file_id, type)
) STRICT, WITHOUT ROWID;
CREATE INDEX fingerprints_value ON fingerprints (type, value);
-- Stored on disk under its hash, shared by everything that uses the same picture.
CREATE TABLE pictures (hash TEXT PRIMARY KEY, width INTEGER, height INTEGER, bytes INTEGER) STRICT, WITHOUT ROWID;

-- The library, shared by everyone who may see it ----------------------------------------------

CREATE TABLE studios (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL COLLATE NOCASE UNIQUE,
  parent_id INTEGER REFERENCES studios ON DELETE SET NULL,
  details TEXT, picture TEXT REFERENCES pictures,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE TABLE tags (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL COLLATE NOCASE UNIQUE,
  sort_name TEXT, details TEXT, picture TEXT REFERENCES pictures,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE TABLE tag_parents (
  parent_id INTEGER NOT NULL REFERENCES tags ON DELETE CASCADE,
  child_id INTEGER NOT NULL REFERENCES tags ON DELETE CASCADE,
  PRIMARY KEY (parent_id, child_id), CHECK (parent_id <> child_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX tag_parents_child ON tag_parents (child_id);
CREATE TABLE performers (
  id INTEGER PRIMARY KEY,
  name TEXT NOT NULL COLLATE NOCASE, disambiguation TEXT,
  gender TEXT, birthdate TEXT, death_date TEXT, career_start TEXT, career_end TEXT,
  country TEXT, ethnicity TEXT, eye_color TEXT, hair_color TEXT,
  height_cm INTEGER, weight_kg INTEGER,
  measurements TEXT,                               -- as given; the next four are read from it
  bust INTEGER, cup TEXT, waist INTEGER, hips INTEGER,
  breast_type TEXT, penis_length_cm REAL, circumcised TEXT, tattoos TEXT, piercings TEXT,
  details TEXT, picture TEXT REFERENCES pictures,
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX performers_name ON performers (name);
CREATE TABLE scenes (
  id INTEGER PRIMARY KEY,
  title TEXT, date TEXT, production_date TEXT, code TEXT, director TEXT, details TEXT,
  studio_id INTEGER REFERENCES studios ON DELETE SET NULL,
  organized INTEGER NOT NULL DEFAULT 0 CHECK (organized IN (0,1)),
  cover TEXT REFERENCES pictures,
  file_id INTEGER REFERENCES files ON DELETE SET NULL, -- the one that is played
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
CREATE INDEX scenes_studio ON scenes (studio_id);
CREATE INDEX scenes_file ON scenes (file_id);
CREATE TABLE scene_files (
  file_id INTEGER PRIMARY KEY REFERENCES files ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE
) STRICT;
CREATE INDEX scene_files_scene ON scene_files (scene_id);
CREATE TABLE scene_tags (
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  tag_id INTEGER NOT NULL REFERENCES tags ON DELETE CASCADE,
  PRIMARY KEY (scene_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX scene_tags_tag ON scene_tags (tag_id);
CREATE TABLE scene_performers (
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  performer_id INTEGER NOT NULL REFERENCES performers ON DELETE CASCADE,
  PRIMARY KEY (scene_id, performer_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX scene_performers_performer ON scene_performers (performer_id);
CREATE TABLE performer_tags (
  performer_id INTEGER NOT NULL REFERENCES performers ON DELETE CASCADE,
  tag_id INTEGER NOT NULL REFERENCES tags ON DELETE CASCADE,
  PRIMARY KEY (performer_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX performer_tags_tag ON performer_tags (tag_id);
CREATE TABLE markers (
  id INTEGER PRIMARY KEY,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  seconds REAL NOT NULL, end_seconds REAL, title TEXT,
  tag_id INTEGER REFERENCES tags ON DELETE SET NULL,
  created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX markers_scene ON markers (scene_id, seconds);
CREATE INDEX markers_tag ON markers (tag_id);
CREATE TABLE marker_tags (
  marker_id INTEGER NOT NULL REFERENCES markers ON DELETE CASCADE,
  tag_id INTEGER NOT NULL REFERENCES tags ON DELETE CASCADE,
  PRIMARY KEY (marker_id, tag_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX marker_tags_tag ON marker_tags (tag_id);

-- The same four things for every kind.
CREATE TABLE aliases (kind TEXT NOT NULL, item INTEGER NOT NULL, alias TEXT NOT NULL COLLATE NOCASE, PRIMARY KEY (kind, item, alias)) STRICT, WITHOUT ROWID;
CREATE INDEX aliases_alias ON aliases (kind, alias);
CREATE TABLE links (kind TEXT NOT NULL, item INTEGER NOT NULL, position INTEGER NOT NULL, url TEXT NOT NULL, PRIMARY KEY (kind, item, position)) STRICT, WITHOUT ROWID;
CREATE INDEX links_url ON links (url);
CREATE TABLE external_ids (kind TEXT NOT NULL, item INTEGER NOT NULL, service TEXT NOT NULL, id TEXT NOT NULL, updated_at INTEGER, PRIMARY KEY (kind, item, service, id)) STRICT, WITHOUT ROWID;
CREATE INDEX external_ids_id ON external_ids (kind, service, id);
CREATE TABLE custom_fields (kind TEXT NOT NULL, item INTEGER NOT NULL, field TEXT NOT NULL, value ANY, PRIMARY KEY (kind, item, field)) STRICT, WITHOUT ROWID;
-- Where a value came from: a person, a service, a scraper or a plugin. A person's is never replaced.
CREATE TABLE sources (kind TEXT NOT NULL, item INTEGER NOT NULL, field TEXT NOT NULL, source TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY (kind, item, field)) STRICT, WITHOUT ROWID;

-- Each person's own ---------------------------------------------------------------------------

CREATE TABLE ratings (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE, kind TEXT NOT NULL, item INTEGER NOT NULL,
  rating INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 100),
  PRIMARY KEY (person_id, kind, item)
) STRICT, WITHOUT ROWID;
CREATE TABLE favorites (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE, kind TEXT NOT NULL, item INTEGER NOT NULL,
  PRIMARY KEY (person_id, kind, item)
) STRICT, WITHOUT ROWID;
CREATE TABLE history (                             -- every play, and every o
  id INTEGER PRIMARY KEY,
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  what TEXT NOT NULL CHECK (what IN ('play','o')), at INTEGER NOT NULL
) STRICT;
CREATE INDEX history_scene ON history (person_id, scene_id, what, at);
CREATE INDEX history_at ON history (person_id, at);
CREATE TABLE progress (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  resume_at REAL NOT NULL DEFAULT 0, watched REAL NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL,
  PRIMARY KEY (person_id, scene_id)
) STRICT, WITHOUT ROWID;
CREATE TABLE saved_filters (
  id INTEGER PRIMARY KEY,
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  page TEXT NOT NULL, name TEXT NOT NULL,
  query TEXT NOT NULL CHECK (json_valid(query)),
  UNIQUE (person_id, page, name)
) STRICT;

-- Work ----------------------------------------------------------------------------------------

CREATE TABLE matches (                             -- found, but not certain enough to apply
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL, item INTEGER NOT NULL, service TEXT NOT NULL, external_id TEXT NOT NULL,
  score REAL NOT NULL, data TEXT NOT NULL CHECK (json_valid(data)),
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open','applied','refused')), at INTEGER NOT NULL,
  UNIQUE (kind, item, service, external_id)
) STRICT;
-- What many changes at once replaced, so a run can be undone.
CREATE TABLE runs (id INTEGER PRIMARY KEY, person_id INTEGER REFERENCES people ON DELETE SET NULL, what TEXT NOT NULL, at INTEGER NOT NULL, undone_at INTEGER) STRICT;
CREATE TABLE changes (
  run_id INTEGER NOT NULL REFERENCES runs ON DELETE CASCADE, kind TEXT NOT NULL, item INTEGER NOT NULL, field TEXT NOT NULL,
  before TEXT, before_source TEXT, after TEXT,     -- values as JSON
  PRIMARY KEY (run_id, kind, item, field)
) STRICT, WITHOUT ROWID;
CREATE TABLE plugins (
  id TEXT PRIMARY KEY, enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0,1)),
  settings TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
  allowed TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(allowed)) -- what the administrator agreed to
) STRICT, WITHOUT ROWID;
CREATE TABLE slots (name TEXT PRIMARY KEY, plugin_id TEXT NOT NULL REFERENCES plugins ON DELETE CASCADE) STRICT, WITHOUT ROWID;
-- The job queue keeps the prototype's table (src/schema.sql).

CREATE VIRTUAL TABLE scenes_fts USING fts5(title, performers, studio, path, details, tokenize='unicode61 remove_diacritics 2', prefix='2 3');

-- Rows by kind have no foreign key, so deleting an item clears them here.
CREATE TRIGGER scenes_gone AFTER DELETE ON scenes BEGIN
  DELETE FROM aliases WHERE kind='scene' AND item=old.id; DELETE FROM links WHERE kind='scene' AND item=old.id;
  DELETE FROM external_ids WHERE kind='scene' AND item=old.id; DELETE FROM custom_fields WHERE kind='scene' AND item=old.id;
  DELETE FROM sources WHERE kind='scene' AND item=old.id; DELETE FROM matches WHERE kind='scene' AND item=old.id;
  DELETE FROM ratings WHERE kind='scene' AND item=old.id; DELETE FROM favorites WHERE kind='scene' AND item=old.id;
  DELETE FROM scenes_fts WHERE rowid=old.id;
END;
CREATE TRIGGER performers_gone AFTER DELETE ON performers BEGIN
  DELETE FROM aliases WHERE kind='performer' AND item=old.id; DELETE FROM links WHERE kind='performer' AND item=old.id;
  DELETE FROM external_ids WHERE kind='performer' AND item=old.id; DELETE FROM custom_fields WHERE kind='performer' AND item=old.id;
  DELETE FROM sources WHERE kind='performer' AND item=old.id; DELETE FROM matches WHERE kind='performer' AND item=old.id;
  DELETE FROM ratings WHERE kind='performer' AND item=old.id; DELETE FROM favorites WHERE kind='performer' AND item=old.id;
END;
CREATE TRIGGER studios_gone AFTER DELETE ON studios BEGIN
  DELETE FROM aliases WHERE kind='studio' AND item=old.id; DELETE FROM links WHERE kind='studio' AND item=old.id;
  DELETE FROM external_ids WHERE kind='studio' AND item=old.id; DELETE FROM custom_fields WHERE kind='studio' AND item=old.id;
  DELETE FROM sources WHERE kind='studio' AND item=old.id; DELETE FROM matches WHERE kind='studio' AND item=old.id;
  DELETE FROM ratings WHERE kind='studio' AND item=old.id; DELETE FROM favorites WHERE kind='studio' AND item=old.id;
END;
CREATE TRIGGER tags_gone AFTER DELETE ON tags BEGIN
  DELETE FROM aliases WHERE kind='tag' AND item=old.id; DELETE FROM links WHERE kind='tag' AND item=old.id;
  DELETE FROM external_ids WHERE kind='tag' AND item=old.id; DELETE FROM custom_fields WHERE kind='tag' AND item=old.id;
  DELETE FROM sources WHERE kind='tag' AND item=old.id; DELETE FROM matches WHERE kind='tag' AND item=old.id;
  DELETE FROM ratings WHERE kind='tag' AND item=old.id; DELETE FROM favorites WHERE kind='tag' AND item=old.id;
END;
PRAGMA user_version = 1;
