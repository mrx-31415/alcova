-- What a run did with each scene it looked at, also those it changed nothing in, for its page of results.
CREATE TABLE run_scenes (
  run_id INTEGER NOT NULL REFERENCES runs ON DELETE CASCADE,
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  outcome TEXT NOT NULL CHECK (outcome IN ('filled', 'suggested', 'nothing')),
  PRIMARY KEY (run_id, scene_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX run_scenes_scene ON run_scenes (scene_id);
