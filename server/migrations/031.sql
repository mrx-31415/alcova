-- Pictures that show what a tag means, or what is easily taken for it: for people, and for plugins that learn tags.
-- One comes from a time in a scene or is given as a file. Each keeps its own picture, so it stays when a file is replaced.
-- Those of a scene are seen only by who sees the scene, so they go when it does.
CREATE TABLE tag_examples (
  id INTEGER PRIMARY KEY AUTOINCREMENT,            -- never given twice: a late undo has to find its own, or nothing
  tag_id INTEGER NOT NULL REFERENCES tags ON DELETE CASCADE,
  shows INTEGER NOT NULL CHECK (shows IN (0,1)),   -- 0: looks like it, and isn't
  picture TEXT NOT NULL REFERENCES pictures,
  scene_id INTEGER REFERENCES scenes ON DELETE CASCADE,
  seconds REAL,
  note TEXT,
  created_at INTEGER NOT NULL,
  gone_at INTEGER,                                 -- taken away, and kept for a while to put back
  UNIQUE (tag_id, picture), CHECK ((scene_id IS NULL) = (seconds IS NULL))
) STRICT;
CREATE INDEX tag_examples_scene ON tag_examples (scene_id);
CREATE INDEX tag_examples_picture ON tag_examples (picture);
