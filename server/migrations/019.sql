-- Whose lists a plugin may make. A row is that person's yes, for this plugin only: without it nothing about them is
-- handed over, and taking it back deletes the row with everything made from it.
CREATE TABLE plugin_people (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  plugin TEXT NOT NULL REFERENCES plugins ON DELETE CASCADE,
  since INTEGER NOT NULL,                          -- when they said yes
  tried_at INTEGER, error TEXT,                    -- the last try, and what went wrong with it
  made_from TEXT, made_at INTEGER,                 -- what the lists were made from, and when that was read
  lanes TEXT CHECK (lanes IS NULL OR json_valid(lanes)),
  PRIMARY KEY (person_id, plugin)
) STRICT;
