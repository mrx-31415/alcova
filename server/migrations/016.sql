-- Collections: scenes that belong together, such as a series, in an order of their own. Everyone's, like studios and tags.
CREATE TABLE collections (
  id INTEGER PRIMARY KEY AUTOINCREMENT,            -- never used again: changes and saved filters still name one that is gone
  name TEXT NOT NULL COLLATE NOCASE UNIQUE,
  details TEXT,
  picture TEXT REFERENCES pictures,                -- empty: the cover of its first scene
  created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
) STRICT;
-- A scene is in a collection once. Places only say what comes before what: they may have gaps.
CREATE TABLE collection_scenes (
  collection_id INTEGER NOT NULL REFERENCES collections ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  place INTEGER NOT NULL,
  PRIMARY KEY (collection_id, scene_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX collection_scenes_place ON collection_scenes (collection_id, place);
CREATE INDEX collection_scenes_scene ON collection_scenes (scene_id);
CREATE TRIGGER collections_gone AFTER DELETE ON collections BEGIN
  DELETE FROM aliases WHERE kind='collection' AND item=old.id; DELETE FROM links WHERE kind='collection' AND item=old.id;
  DELETE FROM external_ids WHERE kind='collection' AND item=old.id; DELETE FROM custom_fields WHERE kind='collection' AND item=old.id;
  DELETE FROM sources WHERE kind='collection' AND item=old.id;
END;
