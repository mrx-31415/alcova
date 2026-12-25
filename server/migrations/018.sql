-- What a plugin shows over time below a scene's video: rows of blocks and scores. Made again with every look.
CREATE TABLE plugin_tracks (
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  plugin TEXT NOT NULL REFERENCES plugins ON DELETE CASCADE,
  file TEXT NOT NULL,                              -- the video it is about, as in plugin_looks
  data TEXT NOT NULL CHECK (json_valid(data)),
  PRIMARY KEY (scene_id, plugin)
) STRICT;
