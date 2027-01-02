-- Sparks: someone liked this, just now. Of a scene, where in it and who it was for if they said so, or of a performer alone.
-- As many as they like. What came from Stash's counter stays in `history` ('o'), as Stash is told of those, and counts as well.
CREATE TABLE sparks (
  id INTEGER PRIMARY KEY AUTOINCREMENT,             -- never used twice, as undoing a merge finds sparks by it
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE,
  scene_id INTEGER REFERENCES scenes ON DELETE CASCADE,
  performer_id INTEGER REFERENCES performers ON DELETE SET NULL, -- nobody of a scene: everyone in it
  seconds REAL CHECK (seconds>=0),
  at INTEGER NOT NULL,
  request TEXT NOT NULL,                            -- the client's own name for it, so that sending it again changes nothing
  CHECK (scene_id IS NOT NULL OR performer_id IS NOT NULL AND seconds IS NULL),
  UNIQUE (person_id, request)
) STRICT;
CREATE INDEX sparks_mine ON sparks (person_id, scene_id);
CREATE INDEX sparks_scene ON sparks (scene_id);
CREATE INDEX sparks_performer ON sparks (performer_id);
CREATE TRIGGER performers_gone_sparks BEFORE DELETE ON performers BEGIN DELETE FROM sparks WHERE performer_id=old.id AND scene_id IS NULL; END;
-- What was saved by the field's old name.
UPDATE saved_filters SET query=replace(query,'"my.o"','"my.sparks"') WHERE instr(query,'"my.o"');
UPDATE moods SET filter=replace(filter,'"my.o"','"my.sparks"') WHERE instr(filter,'"my.o"');
UPDATE moods SET editor=replace(editor,'"my.o"','"my.sparks"') WHERE instr(editor,'"my.o"');
