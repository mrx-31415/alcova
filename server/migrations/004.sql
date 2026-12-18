-- Scenes a scan found, until their details are filled in or someone says they are fine as they are.
CREATE TABLE new_scenes (
  scene_id INTEGER PRIMARY KEY REFERENCES scenes ON DELETE CASCADE,
  state TEXT NOT NULL DEFAULT 'new' CHECK (state IN ('new','asked','looked','adding','done')),
  fill INTEGER NOT NULL DEFAULT 0 CHECK (fill IN (0,1)),     -- fill it in by itself when the match is certain
  early INTEGER NOT NULL DEFAULT 0 CHECK (early IN (0,1)), -- asked before its pictures had a fingerprint; asked again when they do
  asked TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(asked)), -- the services that were asked, as a list of their addresses
  note TEXT,                                               -- why it has no certain match, or how it got its details
  run_id INTEGER REFERENCES runs ON DELETE SET NULL,       -- what filled it in, to undo it
  at INTEGER NOT NULL
) STRICT;
CREATE INDEX new_scenes_state ON new_scenes (state);
-- Why a service's scene was found, and whether that is certain.
ALTER TABLE matches ADD COLUMN why TEXT NOT NULL DEFAULT '';
ALTER TABLE matches ADD COLUMN sure INTEGER NOT NULL DEFAULT 0 CHECK (sure IN (0,1));
-- What scans found before this existed.
INSERT INTO new_scenes(scene_id,at) SELECT id,created_at FROM scenes WHERE created_at>=(SELECT min(started_at) FROM scans) AND title IS NULL AND studio_id IS NULL;
-- A library with hardly anyone of a gender doesn't get more of them by itself.
INSERT INTO server_settings SELECT 'leave_out',json_group_array(g) FROM (SELECT column1 AS g FROM (VALUES ('FEMALE'),('MALE'),('TRANSGENDER_FEMALE'),('TRANSGENDER_MALE'),('INTERSEX'),('NON_BINARY')))
  WHERE (SELECT count(*) FROM performers)>=50 AND (SELECT count(*) FROM performers WHERE gender=g)*20<(SELECT count(*) FROM performers) HAVING count(*)>0;
-- Kinds of tags as a service sorts them, such as "Hair color" among those about people
CREATE TABLE tag_categories (
  id INTEGER PRIMARY KEY,
  service TEXT NOT NULL, external_id TEXT NOT NULL,
  name TEXT NOT NULL, grp TEXT, -- grp: PEOPLE, SCENE or ACTION at StashDB
  description TEXT,
  UNIQUE (service, external_id)
) STRICT;
ALTER TABLE tags ADD COLUMN category_id INTEGER REFERENCES tag_categories ON DELETE SET NULL;
ALTER TABLE tags ADD COLUMN category_at INTEGER; -- when the services were last asked for its category
