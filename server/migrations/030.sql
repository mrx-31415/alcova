-- What a vision model said about pictures of videos (docs/v1/plugin-api.md), so the same is never asked twice. The question
-- is kept as a hash: it is someone's own words. An answer counts only while the file has this size and time, and for the
-- plugin's version and settings it was made with. It is no rating, and nothing else in Alcova reads it.
CREATE TABLE picture_answers (
  plugin TEXT NOT NULL, base TEXT NOT NULL, question TEXT NOT NULL,
  file_id INTEGER NOT NULL REFERENCES files ON DELETE CASCADE,
  size INTEGER NOT NULL, mtime_ns INTEGER NOT NULL,
  at_us INTEGER NOT NULL,
  says TEXT NOT NULL CHECK (says IN ('yes','no','unsure')),
  made_at INTEGER NOT NULL,
  PRIMARY KEY (plugin, base, question, file_id, size, mtime_ns, at_us)
) STRICT, WITHOUT ROWID;
CREATE INDEX picture_answers_file ON picture_answers (file_id);
