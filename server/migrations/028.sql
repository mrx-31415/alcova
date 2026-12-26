-- Frames of videos as vectors, made by plugins (docs/v1/visual-index.md). The vectors are in files below `visual/`; here is
-- what they are of. A profile is one model exactly: vectors of two of them can't be compared, so a new version of a model
-- is a new one beside the old. Numbers are never used again, so an old frame's id never means another frame.
CREATE TABLE visual_profiles (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  plugin TEXT NOT NULL,                            -- not a reference: a plugin's folder may be away for a moment
  model TEXT NOT NULL, weights TEXT NOT NULL, preparation TEXT NOT NULL, dims INTEGER NOT NULL,
  made_at INTEGER NOT NULL,
  UNIQUE (plugin, model, weights, preparation, dims)
) STRICT;
-- The frames of one file. They count only while the file has this size and time.
CREATE TABLE visual_sets (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  profile_id INTEGER NOT NULL REFERENCES visual_profiles ON DELETE CASCADE,
  file_id INTEGER NOT NULL REFERENCES files ON DELETE CASCADE,
  size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
  spacing INTEGER NOT NULL,                        -- seconds in a window, which has at most one frame
  stream INTEGER NOT NULL, tb_num INTEGER NOT NULL, tb_den INTEGER NOT NULL, start_us INTEGER NOT NULL,
  frames INTEGER NOT NULL,
  missed TEXT NOT NULL CHECK (json_valid(missed)), -- windows without a frame, and why
  segment INTEGER NOT NULL, at_byte INTEGER NOT NULL, bytes INTEGER NOT NULL, hash TEXT NOT NULL,
  made_at INTEGER NOT NULL,
  UNIQUE (profile_id, file_id)
) STRICT;
CREATE INDEX visual_sets_file ON visual_sets (file_id);
