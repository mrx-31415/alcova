-- What plugins found in scenes' videos, waiting for someone to add it as moments or say no.
-- One look per scene and plugin. `file` is the file as it was read: another file makes what was found stale.
CREATE TABLE plugin_looks (
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE, plugin TEXT NOT NULL,
  file TEXT NOT NULL, base TEXT NOT NULL, found INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (scene_id, plugin)
) STRICT, WITHOUT ROWID;
-- Answers stay after the plugin is gone, so what was refused isn't proposed again when it comes back.
CREATE TABLE plugin_found (
  id INTEGER PRIMARY KEY,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE, plugin TEXT NOT NULL,
  label TEXT NOT NULL, seconds REAL NOT NULL, end_seconds REAL, sure REAL,
  state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open','added','refused')), at INTEGER NOT NULL
) STRICT;
CREATE INDEX plugin_found_scene ON plugin_found (scene_id, plugin, state);
-- The tag each of a plugin's labels stands for. Matched by name the first time a label is seen, then the administrator's.
CREATE TABLE plugin_labels (
  plugin TEXT NOT NULL, label TEXT NOT NULL, tag_id INTEGER REFERENCES tags ON DELETE SET NULL,
  PRIMARY KEY (plugin, label)
) STRICT, WITHOUT ROWID;
CREATE INDEX plugin_labels_tag ON plugin_labels (tag_id);
-- Whether a scene is being looked at is asked with its page, also while thousands of jobs wait.
CREATE INDEX jobs_item ON jobs (kind, item);
