-- A rating someone gave by hand, which the ladder of their picks leaves alone when it sets ratings by itself (docs/v1/plugin-picks.md).
-- 0: set from the ladder, 1: given by hand, 2: given by hand over one from the ladder. For both by hand `before` is the rating itself.
ALTER TABLE picks_rated ADD COLUMN own INTEGER NOT NULL DEFAULT 0 CHECK (own IN (0,1,2));
