-- How a plugin that looks through videos goes about it: whether new scenes are looked at by themselves, and what
-- happens to what it finds.
ALTER TABLE plugins ADD COLUMN scans TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(scans));
-- Tags a plugin says fit a whole scene, by its own word for them. Answers stay, as with found moments.
CREATE TABLE plugin_scene_tags (
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE, plugin TEXT NOT NULL,
  label TEXT NOT NULL, sure REAL,
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open','added','refused')), at INTEGER NOT NULL,
  PRIMARY KEY (scene_id, plugin, label)
) STRICT, WITHOUT ROWID;
