-- A mood is for now, so a device leaves it by itself at a time it chose, such as the next morning. And what its editor showed.
ALTER TABLE sessions ADD COLUMN mood_until INTEGER;
ALTER TABLE moods ADD COLUMN editor TEXT CHECK (editor IS NULL OR json_valid(editor));
