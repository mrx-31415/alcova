-- Keeping Alcova in step with a connected Stash. `gone_at`: when the item was no longer in Stash; it stays here.
ALTER TABLE stash_links ADD COLUMN gone_at INTEGER;
-- Per synced field, the last value both sides agreed on, as JSON in Alcova's terms. A field that differs from it on one
-- side changed there; on both sides, it waits for someone's choice. Sending changes back reads it too.
CREATE TABLE stash_agreed (
  stash TEXT NOT NULL, kind TEXT NOT NULL, item INTEGER NOT NULL, field TEXT NOT NULL,
  value TEXT NOT NULL CHECK (json_valid(value)),
  PRIMARY KEY (stash, kind, item, field)
) STRICT, WITHOUT ROWID;
-- Fields both sides changed since they last agreed, with each side's value then.
CREATE TABLE stash_choices (
  stash TEXT NOT NULL, kind TEXT NOT NULL, item INTEGER NOT NULL, field TEXT NOT NULL,
  ours TEXT NOT NULL CHECK (json_valid(ours)), theirs TEXT NOT NULL CHECK (json_valid(theirs)), at INTEGER NOT NULL,
  PRIMARY KEY (stash, kind, item, field)
) STRICT, WITHOUT ROWID;
