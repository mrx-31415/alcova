-- What a run did with each performer it looked at, also those it changed nothing for, for its page of results.
CREATE TABLE run_people (
  run_id INTEGER NOT NULL REFERENCES runs ON DELETE CASCADE,
  performer_id INTEGER NOT NULL REFERENCES performers ON DELETE CASCADE,
  outcome TEXT NOT NULL CHECK (outcome IN ('filled', 'current', 'suggested', 'nothing')),
  PRIMARY KEY (run_id, performer_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX run_people_performer ON run_people (performer_id);
