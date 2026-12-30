-- Vectors of exact moments that a plugin asked for, beside those spread over the whole video. Each counts only while its
-- file has this size and time. Without a vector and a problem it is still to be made.
CREATE TABLE visual_points (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  profile_id INTEGER NOT NULL REFERENCES visual_profiles ON DELETE CASCADE,
  file_id INTEGER NOT NULL REFERENCES files ON DELETE CASCADE,
  size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
  us INTEGER NOT NULL CHECK (us >= 0),             -- what was asked for, in millionths of a second
  found_us INTEGER,                                -- when the picture there begins
  vector BLOB, problem TEXT,
  UNIQUE (profile_id, file_id, us)
) STRICT;
CREATE INDEX visual_points_file ON visual_points (file_id);
CREATE INDEX visual_points_made ON visual_points (profile_id) WHERE vector IS NOT NULL;
CREATE INDEX visual_points_wanted ON visual_points (profile_id, file_id) WHERE vector IS NULL AND problem IS NULL;
