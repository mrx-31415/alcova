-- A connected Stash: what each item here is called there, so keeping both in step and sending changes back know
-- what is what. `made` is set when the copy brought the item in, rather than finding it here already.
CREATE TABLE stash_links (
  stash TEXT NOT NULL, kind TEXT NOT NULL CHECK (kind IN ('scene','performer','studio','tag','moment')), stash_id TEXT NOT NULL,
  item INTEGER NOT NULL, run_id INTEGER REFERENCES runs ON DELETE SET NULL, made INTEGER NOT NULL DEFAULT 0 CHECK (made IN (0,1)),
  PRIMARY KEY (stash, kind, stash_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX stash_links_item ON stash_links (kind, item);
CREATE INDEX stash_links_run ON stash_links (run_id);
-- What a copy added to things that were here before, so that undo takes away exactly that: a play, a rating, a
-- favourite, where someone stopped, a custom field, a picture or a folder. `key` is the row as JSON.
CREATE TABLE stash_added (run_id INTEGER NOT NULL REFERENCES runs ON DELETE CASCADE, what TEXT NOT NULL, key TEXT NOT NULL CHECK (json_valid(key))) STRICT;
CREATE INDEX stash_added_run ON stash_added (run_id);
