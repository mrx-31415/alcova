-- Settings of the server itself, as JSON values.
CREATE TABLE server_settings (name TEXT PRIMARY KEY, value TEXT NOT NULL CHECK (json_valid(value))) STRICT, WITHOUT ROWID;
-- Who uses a picture decides who may see it.
CREATE INDEX scenes_cover ON scenes (cover);
CREATE INDEX performers_picture ON performers (picture);
CREATE INDEX studios_picture ON studios (picture);
CREATE INDEX tags_picture ON tags (picture);
