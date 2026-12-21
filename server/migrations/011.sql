-- Plugins the administrator put in plugins/, and what they made. A row exists once a plugin has been seen.
-- The first version's tables were placeholders that nothing used: slots are a plugin's kinds now, one plugin on per kind.
DROP TABLE slots;
DROP TABLE plugins;
CREATE TABLE plugins (
  id TEXT PRIMARY KEY,
  state TEXT NOT NULL DEFAULT 'off' CHECK (state IN ('off','on','waiting')),
  version TEXT NOT NULL,
  -- Fingerprint of the version, the settings and the contract: what the plugin made must match it to be shown.
  base TEXT NOT NULL,
  granted TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(granted)),
  settings TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(settings)),
  selection TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(selection)),
  chosen_by INTEGER REFERENCES people(id) ON DELETE SET NULL,
  changed_at INTEGER NOT NULL
) STRICT;
-- One picture or clip per item, plugin and kind. It is current while the item's photo and the plugin's base are what
-- they were when it was made, so being stale is a comparison and never a guess.
CREATE TABLE plugin_media (
  item_kind TEXT NOT NULL, item_id INTEGER NOT NULL,
  plugin TEXT NOT NULL REFERENCES plugins(id) ON DELETE CASCADE, kind TEXT NOT NULL,
  photo TEXT NOT NULL, base TEXT NOT NULL,
  hash TEXT NOT NULL, type TEXT NOT NULL, bytes INTEGER NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, duration_ms INTEGER NOT NULL,
  made_at INTEGER NOT NULL,
  PRIMARY KEY (item_kind, item_id, plugin, kind)
) STRICT;
