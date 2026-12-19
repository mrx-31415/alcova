-- The editable choices include names and grouping that the query alone can't recover.
ALTER TABLE saved_filters ADD COLUMN editor TEXT CHECK (editor IS NULL OR json_valid(editor));
