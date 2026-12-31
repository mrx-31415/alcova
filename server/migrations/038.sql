-- The pick that decided a tournament, with how many were in it (docs/v1/plugin-picks.md). Who won it has a trophy, and both when it says they
-- are the same. It is part of the pick, so that it goes, comes back and is merged with it.
ALTER TABLE picks ADD COLUMN cup INTEGER CHECK (cup BETWEEN 2 AND 1024);
