-- Moods: filters someone gave a name, each of which can apply to all of Alcova at once. The current one belongs to a device.
CREATE TABLE moods (
  id INTEGER PRIMARY KEY,
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  name TEXT NOT NULL COLLATE NOCASE,
  filter TEXT NOT NULL CHECK (json_valid(filter)),
  guesses INTEGER NOT NULL DEFAULT 1 CHECK (guesses IN (0,1)), -- what a plugin found and nobody answered also leaves a scene out
  created_at INTEGER NOT NULL,
  UNIQUE (person_id, name)
) STRICT;
ALTER TABLE sessions ADD COLUMN mood_id INTEGER REFERENCES moods ON DELETE SET NULL;
-- What waits for an answer is a small part of what was ever found, and a mood looks for it each time it is worked out.
CREATE INDEX plugin_found_open ON plugin_found (plugin, label) WHERE state='open';
CREATE INDEX plugin_scene_tags_open ON plugin_scene_tags (plugin, label) WHERE state='open';
