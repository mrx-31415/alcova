-- More of a plugin's words for a moment it found, such as of which kind it is: a list, each a tag it gets as well.
ALTER TABLE plugin_found ADD COLUMN more TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(more));
