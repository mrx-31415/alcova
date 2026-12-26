-- What a custom field is called and means, for everyone. One without a row is shown by its own name.
CREATE TABLE custom_names (
  kind TEXT NOT NULL CHECK (kind IN ('scene','performer')), field TEXT NOT NULL,
  label TEXT, about TEXT, hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0,1)),
  removed_at INTEGER, -- since then a copy or sync from Stash doesn't bring it back
  PRIMARY KEY (kind, field)
) STRICT, WITHOUT ROWID;
-- The values of removed fields, until they are put back or deleted for good.
CREATE TABLE custom_removed (kind TEXT NOT NULL, item INTEGER NOT NULL, field TEXT NOT NULL, value ANY, PRIMARY KEY (kind, field, item)) STRICT, WITHOUT ROWID;
CREATE INDEX custom_removed_item ON custom_removed (kind, item);
CREATE TRIGGER scenes_gone_removed AFTER DELETE ON scenes BEGIN DELETE FROM custom_removed WHERE kind='scene' AND item=old.id; END;
CREATE TRIGGER performers_gone_removed AFTER DELETE ON performers BEGIN DELETE FROM custom_removed WHERE kind='performer' AND item=old.id; END;
