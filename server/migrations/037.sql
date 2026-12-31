-- Ratings made from the ladder of someone's picks (docs/v1/plugin-picks.md), with the one from before. Only while the rating is still the one
-- set here is it the ladder's to change or to take back.
CREATE TABLE picks_rated (
  person_id INTEGER NOT NULL REFERENCES people ON DELETE CASCADE, kind TEXT NOT NULL CHECK (kind IN ('performer','studio','tag')),
  item INTEGER NOT NULL, before INTEGER, rating INTEGER NOT NULL, at INTEGER NOT NULL,
  PRIMARY KEY (person_id, kind, item)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER performers_gone_rated AFTER DELETE ON performers BEGIN DELETE FROM picks_rated WHERE kind='performer' AND item=old.id; END;
CREATE TRIGGER studios_gone_rated AFTER DELETE ON studios BEGIN DELETE FROM picks_rated WHERE kind='studio' AND item=old.id; END;
CREATE TRIGGER tags_gone_rated AFTER DELETE ON tags BEGIN DELETE FROM picks_rated WHERE kind='tag' AND item=old.id; END;
