-- How fast a plugin was with each choice of its settings, on this server (no machine) or a worker machine. The last try of each.
CREATE TABLE plugin_trials (
  plugin TEXT NOT NULL REFERENCES plugins(id) ON DELETE CASCADE,
  machine TEXT NOT NULL DEFAULT '',
  said TEXT NOT NULL CHECK (json_valid(said)),
  at INTEGER NOT NULL,
  PRIMARY KEY (plugin, machine)
) STRICT, WITHOUT ROWID;
