-- What is personal belongs to a profile, one way of using Alcova. Each person has at least one, and their first has all that was theirs.
CREATE TABLE profiles (
  id INTEGER PRIMARY KEY AUTOINCREMENT, -- never used twice, as what was changed is remembered by it
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  name TEXT NOT NULL COLLATE NOCASE,
  settings TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
  created_at INTEGER NOT NULL,
  icon TEXT,
  filter TEXT CHECK (filter IS NULL OR json_valid(filter)), -- its limit: what doesn't fit isn't there
  guesses INTEGER NOT NULL DEFAULT 1 CHECK (guesses IN (0,1)), -- for the limit, as in a mood
  editor TEXT CHECK (editor IS NULL OR json_valid(editor)),
  edits INTEGER NOT NULL DEFAULT 1 CHECK (edits IN (0,1)), -- whether the library can be changed in it, if its person may
  UNIQUE (person_id, name)
) STRICT;
-- The first has the number of its person, as earlier changes to ratings were written down under that.
INSERT INTO profiles(id,person_id,name,settings,created_at) SELECT id,id,name,settings,created_at FROM people;
CREATE TRIGGER people_profile AFTER INSERT ON people BEGIN INSERT INTO profiles(person_id,name,created_at) VALUES(new.id,new.name,new.created_at); END;
ALTER TABLE people DROP COLUMN settings;
-- Undoing has to find whose ratings it puts back.
ALTER TABLE runs ADD COLUMN profile_id INTEGER REFERENCES profiles ON DELETE SET NULL;
UPDATE runs SET profile_id=person_id;
UPDATE changes SET before=replace(before,'"person_id":','"profile_id":') WHERE instr(before,'"person_id":');

-- Else renaming stops at the triggers that clear these tables.
PRAGMA legacy_alter_table=ON;

CREATE TABLE ratings_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE, kind TEXT NOT NULL, item INTEGER NOT NULL,
  rating INTEGER NOT NULL CHECK (rating BETWEEN 1 AND 100),
  PRIMARY KEY (profile_id, kind, item)
) STRICT, WITHOUT ROWID;
INSERT INTO ratings_new(profile_id,kind,item,rating) SELECT person_id,kind,item,rating FROM ratings;

CREATE TABLE favorites_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE, kind TEXT NOT NULL, item INTEGER NOT NULL,
  PRIMARY KEY (profile_id, kind, item)
) STRICT, WITHOUT ROWID;
INSERT INTO favorites_new(profile_id,kind,item) SELECT person_id,kind,item FROM favorites;

CREATE TABLE progress_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  resume_at REAL NOT NULL DEFAULT 0, watched REAL NOT NULL DEFAULT 0, updated_at INTEGER NOT NULL,
  PRIMARY KEY (profile_id, scene_id)
) STRICT, WITHOUT ROWID;
INSERT INTO progress_new(profile_id,scene_id,resume_at,watched,updated_at) SELECT person_id,scene_id,resume_at,watched,updated_at FROM progress;

CREATE TABLE sparks_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,             -- never used twice, as undoing a merge finds sparks by it
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  scene_id INTEGER REFERENCES scenes ON DELETE CASCADE,
  performer_id INTEGER REFERENCES performers ON DELETE SET NULL, -- nobody of a scene: everyone in it
  seconds REAL CHECK (seconds>=0),
  at INTEGER NOT NULL,
  request TEXT NOT NULL,                            -- the client's own name for it, so that sending it again changes nothing
  CHECK (scene_id IS NOT NULL OR performer_id IS NOT NULL AND seconds IS NULL),
  UNIQUE (profile_id, request)
) STRICT;
INSERT INTO sparks_new(id,profile_id,scene_id,performer_id,seconds,at,request) SELECT id,person_id,scene_id,performer_id,seconds,at,request FROM sparks;
CREATE TABLE history_new (                             -- every play, and every o
  id INTEGER PRIMARY KEY,
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  what TEXT NOT NULL CHECK (what IN ('play','o')), at INTEGER NOT NULL
) STRICT;
INSERT INTO history_new(id,profile_id,scene_id,what,at) SELECT id,person_id,scene_id,what,at FROM history;

CREATE TABLE picks_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,             -- never used twice, as undoing a merge finds picks by it
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('performer','studio','tag')),
  left_id INTEGER NOT NULL, right_id INTEGER NOT NULL, -- as they were shown
  says TEXT NOT NULL CHECK (says IN ('left','right','tie')),
  scene_id INTEGER REFERENCES scenes ON DELETE SET NULL, -- the one both were shown from
  at INTEGER NOT NULL,
  request TEXT NOT NULL, cup INTEGER CHECK (cup BETWEEN 2 AND 1024),                            -- the client's own name for it, so that sending it again changes nothing
  CHECK (left_id<>right_id),
  UNIQUE (profile_id, request)
) STRICT;
INSERT INTO picks_new(id,profile_id,kind,left_id,right_id,says,scene_id,at,request,cup) SELECT id,person_id,kind,left_id,right_id,says,scene_id,at,request,cup FROM picks;

CREATE TABLE picks_rated_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE, kind TEXT NOT NULL CHECK (kind IN ('performer','studio','tag')),
  item INTEGER NOT NULL, before INTEGER, rating INTEGER NOT NULL, at INTEGER NOT NULL, own INTEGER NOT NULL DEFAULT 0 CHECK (own IN (0,1,2)),
  PRIMARY KEY (profile_id, kind, item)
) STRICT, WITHOUT ROWID;
INSERT INTO picks_rated_new(profile_id,kind,item,before,rating,at,own) SELECT person_id,kind,item,before,rating,at,own FROM picks_rated;

CREATE TABLE pairs_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE, plugin TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('performer','studio','tag')),
  left_id INTEGER NOT NULL, right_id INTEGER NOT NULL,
  scene_id INTEGER REFERENCES scenes ON DELETE CASCADE, -- the one both are in, if it is about that
  worth REAL NOT NULL, made_at INTEGER NOT NULL,
  PRIMARY KEY (profile_id, plugin, kind, left_id, right_id), CHECK (left_id<>right_id)
) STRICT, WITHOUT ROWID;
INSERT INTO pairs_new(profile_id,plugin,kind,left_id,right_id,scene_id,worth,made_at) SELECT person_id,plugin,kind,left_id,right_id,scene_id,worth,made_at FROM pairs;

CREATE TABLE pairs_later_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE, kind TEXT NOT NULL,
  one INTEGER NOT NULL, other INTEGER NOT NULL, until INTEGER NOT NULL,
  PRIMARY KEY (profile_id, kind, one, other)
) STRICT, WITHOUT ROWID;
INSERT INTO pairs_later_new(profile_id,kind,one,other,until) SELECT person_id,kind,one,other,until FROM pairs_later;

CREATE TABLE saved_filters_new (
  id INTEGER PRIMARY KEY,
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  page TEXT NOT NULL, name TEXT NOT NULL,
  query TEXT NOT NULL CHECK (json_valid(query)), editor TEXT CHECK (editor IS NULL OR json_valid(editor)),
  UNIQUE (profile_id, page, name)
) STRICT;
INSERT INTO saved_filters_new(id,profile_id,page,name,query,editor) SELECT id,person_id,page,name,query,editor FROM saved_filters;

CREATE TABLE moods_new (
  id INTEGER PRIMARY KEY,
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  name TEXT NOT NULL COLLATE NOCASE,
  filter TEXT NOT NULL CHECK (json_valid(filter)),
  guesses INTEGER NOT NULL DEFAULT 1 CHECK (guesses IN (0,1)), -- what a plugin found and nobody answered also leaves a scene out
  created_at INTEGER NOT NULL, editor TEXT CHECK (editor IS NULL OR json_valid(editor)), icon TEXT,
  UNIQUE (profile_id, name)
) STRICT;
INSERT INTO moods_new(id,profile_id,name,filter,guesses,created_at,editor,icon) SELECT id,person_id,name,filter,guesses,created_at,editor,icon FROM moods;

CREATE TABLE plugin_people_new (
  profile_id INTEGER NOT NULL REFERENCES profiles ON DELETE CASCADE,
  plugin TEXT NOT NULL REFERENCES plugins ON DELETE CASCADE,
  since INTEGER NOT NULL,                          -- when they said yes
  tried_at INTEGER, error TEXT,                    -- the last try, and what went wrong with it
  made_from TEXT, made_at INTEGER,                 -- what the lists were made from, and when that was read
  lanes TEXT CHECK (lanes IS NULL OR json_valid(lanes)),
  PRIMARY KEY (profile_id, plugin)
) STRICT;
INSERT INTO plugin_people_new(profile_id,plugin,since,tried_at,error,made_from,made_at,lanes) SELECT person_id,plugin,since,tried_at,error,made_from,made_at,lanes FROM plugin_people;

CREATE TABLE plugin_pages_new (
  profile_id INTEGER NOT NULL, plugin TEXT NOT NULL,
  id TEXT NOT NULL, place INTEGER NOT NULL,        -- its address, and its order among the plugin's pages
  name TEXT NOT NULL,
  body TEXT NOT NULL CHECK (json_valid(body)),
  PRIMARY KEY (profile_id, plugin, id),
  FOREIGN KEY (profile_id, plugin) REFERENCES plugin_people_new ON DELETE CASCADE
) STRICT;
INSERT INTO plugin_pages_new(profile_id,plugin,id,place,name,body) SELECT person_id,plugin,id,place,name,body FROM plugin_pages;

CREATE TABLE sessions_new (
  hash BLOB PRIMARY KEY,                           -- of the token; the token itself is never stored
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  device TEXT NOT NULL,
  created_at INTEGER NOT NULL, used_at INTEGER NOT NULL, expires_at INTEGER NOT NULL,
  profile_id INTEGER REFERENCES profiles ON DELETE SET NULL, -- the one this device is in, else their first
  mood_id INTEGER REFERENCES moods_new ON DELETE SET NULL,
  mood_until INTEGER) STRICT, WITHOUT ROWID;
INSERT INTO sessions_new(hash,person_id,device,created_at,used_at,expires_at,mood_id,mood_until) SELECT hash,person_id,device,created_at,used_at,expires_at,mood_id,mood_until FROM sessions;

-- The numbers of picks go on from where they were, also if the last ones are gone.
DELETE FROM sqlite_sequence WHERE name IN ('picks_new','sparks_new');
INSERT INTO sqlite_sequence SELECT name||'_new',seq FROM sqlite_sequence WHERE name IN ('picks','sparks');

-- Those that refer to others first, as dropping a table empties it.
DROP TABLE sessions;
DROP TABLE plugin_pages;
DROP TABLE ratings;
DROP TABLE favorites;
DROP TABLE progress;
DROP TRIGGER performers_gone_sparks;
DROP TABLE history;
DROP TABLE sparks;
DROP TABLE picks;
DROP TABLE picks_rated;
DROP TABLE pairs;
DROP TABLE pairs_later;
DROP TABLE saved_filters;
DROP TABLE moods;
DROP TABLE plugin_people;
ALTER TABLE ratings_new RENAME TO ratings;
ALTER TABLE favorites_new RENAME TO favorites;
ALTER TABLE progress_new RENAME TO progress;
ALTER TABLE history_new RENAME TO history;
ALTER TABLE sparks_new RENAME TO sparks;
ALTER TABLE picks_new RENAME TO picks;
ALTER TABLE picks_rated_new RENAME TO picks_rated;
ALTER TABLE pairs_new RENAME TO pairs;
ALTER TABLE pairs_later_new RENAME TO pairs_later;
ALTER TABLE saved_filters_new RENAME TO saved_filters;
ALTER TABLE moods_new RENAME TO moods;
ALTER TABLE plugin_people_new RENAME TO plugin_people;
ALTER TABLE plugin_pages_new RENAME TO plugin_pages;
ALTER TABLE sessions_new RENAME TO sessions;
PRAGMA legacy_alter_table=OFF;

CREATE INDEX history_scene ON history (profile_id, scene_id, what, at);
CREATE INDEX history_at ON history (profile_id, at);
CREATE INDEX sparks_mine ON sparks (profile_id, scene_id);
CREATE INDEX sparks_scene ON sparks (scene_id);
CREATE INDEX sparks_performer ON sparks (performer_id);
CREATE INDEX picks_left ON picks (kind, left_id);
CREATE INDEX picks_right ON picks (kind, right_id);
CREATE INDEX picks_scene ON picks (scene_id);
CREATE INDEX pairs_scene ON pairs (scene_id);
CREATE TRIGGER performers_gone_sparks BEFORE DELETE ON performers BEGIN DELETE FROM sparks WHERE performer_id=old.id AND scene_id IS NULL; END;
