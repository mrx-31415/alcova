-- Files that couldn't be read, and why. Kept with the file, as failed work can be forgotten and a broken file stays broken.
CREATE TABLE unreadable (
  file_id INTEGER PRIMARY KEY REFERENCES files ON DELETE CASCADE,
  reason TEXT NOT NULL,                            -- see `unreadable.rs`
  said TEXT NOT NULL,                              -- what went wrong, in the words of whatever found it
  tried_at INTEGER NOT NULL
) STRICT;
-- Those that failed before, or were never read, are tried once more, which finds out why.
DELETE FROM jobs WHERE kind='read' AND state='failed';
INSERT OR IGNORE INTO jobs(kind,item,options,priority,run_after,created_at)
  SELECT 'read',f.id,'{}',50,0,unixepoch() FROM files f WHERE f.missing_since IS NULL AND f.duration IS NULL AND f.container IS NULL
    AND NOT EXISTS(SELECT 1 FROM scene_files x WHERE x.file_id=f.id) AND NOT EXISTS(SELECT 1 FROM jobs j WHERE j.kind='read' AND j.item=f.id AND j.state='waiting');
