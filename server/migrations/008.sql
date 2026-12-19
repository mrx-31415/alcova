-- An older tag undo must leave a moment's later choice of tags alone, even if its id was reused.
ALTER TABLE markers ADD COLUMN tags_after_run INTEGER NOT NULL DEFAULT 0;
