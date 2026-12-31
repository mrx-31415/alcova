-- Which of two someone would rather see more of (docs/v1/plugin-picks.md). It is theirs, as a rating is: plugins say what to
-- ask and may learn from it, and it stays when they go.
CREATE TABLE picks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,             -- never used twice, as undoing a merge finds picks by it
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('performer','studio','tag')),
  left_id INTEGER NOT NULL, right_id INTEGER NOT NULL, -- as they were shown
  says TEXT NOT NULL CHECK (says IN ('left','right','tie')),
  scene_id INTEGER REFERENCES scenes ON DELETE SET NULL, -- the one both were shown from
  at INTEGER NOT NULL,
  request TEXT NOT NULL,                            -- the client's own name for it, so that sending it again changes nothing
  CHECK (left_id<>right_id),
  UNIQUE (person_id, request)
) STRICT;
CREATE INDEX picks_left ON picks (kind, left_id);
CREATE INDEX picks_right ON picks (kind, right_id);
CREATE INDEX picks_scene ON picks (scene_id);
CREATE TRIGGER performers_gone_picks AFTER DELETE ON performers BEGIN DELETE FROM picks WHERE kind='performer' AND old.id IN (left_id,right_id); END;
CREATE TRIGGER studios_gone_picks AFTER DELETE ON studios BEGIN DELETE FROM picks WHERE kind='studio' AND old.id IN (left_id,right_id); END;
CREATE TRIGGER tags_gone_picks AFTER DELETE ON tags BEGIN DELETE FROM picks WHERE kind='tag' AND old.id IN (left_id,right_id); END;
