-- Services that were asked about a scene's file and knew nothing of it. What was asked before this isn't always known.
CREATE TABLE not_found (
  scene_id INTEGER NOT NULL REFERENCES scenes ON DELETE CASCADE,
  service TEXT NOT NULL,
  at INTEGER NOT NULL,
  PRIMARY KEY (scene_id, service)
) STRICT, WITHOUT ROWID;
INSERT INTO not_found SELECT n.scene_id,j.value,n.at FROM new_scenes n, json_each(n.asked) j
  WHERE j.type='text' AND NOT EXISTS (SELECT 1 FROM matches m WHERE m.kind='scene' AND m.item=n.scene_id AND m.service=j.value)
  AND NOT EXISTS (SELECT 1 FROM external_ids e WHERE e.kind='scene' AND e.item=n.scene_id AND e.service=j.value)
  GROUP BY 1,2;
