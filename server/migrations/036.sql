-- Two things a plugin would like someone to choose between (docs/v1/plugin-picks.md), made ahead so that no page waits for it.
-- `worth` compares pairs of one plugin only.
CREATE TABLE pairs (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE, plugin TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('performer','studio','tag')),
  left_id INTEGER NOT NULL, right_id INTEGER NOT NULL,
  scene_id INTEGER REFERENCES scenes ON DELETE CASCADE, -- the one both are in, if it is about that
  worth REAL NOT NULL, made_at INTEGER NOT NULL,
  PRIMARY KEY (person_id, plugin, kind, left_id, right_id), CHECK (left_id<>right_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX pairs_scene ON pairs (scene_id);
-- Not now: this pair isn't asked again until then, whichever plugin has it. `one` is the lower id of the two.
CREATE TABLE pairs_later (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE, kind TEXT NOT NULL,
  one INTEGER NOT NULL, other INTEGER NOT NULL, until INTEGER NOT NULL,
  PRIMARY KEY (person_id, kind, one, other)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER performers_gone_pairs AFTER DELETE ON performers BEGIN DELETE FROM pairs WHERE kind='performer' AND old.id IN (left_id,right_id); DELETE FROM pairs_later WHERE kind='performer' AND old.id IN (one,other); END;
CREATE TRIGGER studios_gone_pairs AFTER DELETE ON studios BEGIN DELETE FROM pairs WHERE kind='studio' AND old.id IN (left_id,right_id); DELETE FROM pairs_later WHERE kind='studio' AND old.id IN (one,other); END;
CREATE TRIGGER tags_gone_pairs AFTER DELETE ON tags BEGIN DELETE FROM pairs WHERE kind='tag' AND old.id IN (left_id,right_id); DELETE FROM pairs_later WHERE kind='tag' AND old.id IN (one,other); END;
