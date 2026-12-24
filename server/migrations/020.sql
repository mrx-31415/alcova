-- Pages a plugin made for a person, as blocks that Alcova draws. They go with that person's yes.
CREATE TABLE plugin_pages (
  person_id INTEGER NOT NULL, plugin TEXT NOT NULL,
  id TEXT NOT NULL, place INTEGER NOT NULL,        -- its address, and its order among the plugin's pages
  name TEXT NOT NULL,
  body TEXT NOT NULL CHECK (json_valid(body)),
  PRIMARY KEY (person_id, plugin, id),
  FOREIGN KEY (person_id, plugin) REFERENCES plugin_people ON DELETE CASCADE
) STRICT;
