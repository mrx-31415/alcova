-- Sending changes back to a connected Stash. When an item was made in Stash, as Stash says, so an id Stash gives to
-- something else later is never written to.
ALTER TABLE stash_links ADD COLUMN stash_created INTEGER;
-- Each change sent, or about to be: written down before it goes, so an answer that never came is checked, not sent
-- twice. `before` is the value both sides agreed on, `after` the one sent; for plays and Os, `after` is the time.
CREATE TABLE stash_sends (
  id INTEGER PRIMARY KEY, stash TEXT NOT NULL, run_id INTEGER REFERENCES runs ON DELETE SET NULL,
  kind TEXT NOT NULL, item INTEGER NOT NULL, stash_id TEXT NOT NULL, field TEXT NOT NULL,
  before TEXT CHECK (before IS NULL OR json_valid(before)), after TEXT CHECK (after IS NULL OR json_valid(after)),
  state TEXT NOT NULL CHECK (state IN ('sending','sent','unsure','waiting','refused','changed','gone','reused','missing')),
  attempts INTEGER NOT NULL DEFAULT 0, note TEXT, at INTEGER NOT NULL
) STRICT;
CREATE INDEX stash_sends_field ON stash_sends (stash, kind, item, field);
CREATE INDEX stash_sends_state ON stash_sends (state) WHERE state IN ('sending','unsure','waiting');
-- What Alcova had when an item it had already was linked, where that differed from Stash: it isn't sent until
-- it changes here. Otherwise linking a library in use would send all its own old values to Stash.
ALTER TABLE stash_agreed ADD COLUMN kept TEXT CHECK (kept IS NULL OR json_valid(kept));
