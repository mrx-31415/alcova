-- Every tag a service knows, to match the library's own tags against, even those not linked yet.
CREATE TABLE service_tags(
    service TEXT NOT NULL, id TEXT NOT NULL, name TEXT NOT NULL, aliases TEXT NOT NULL DEFAULT '[]', description TEXT,
    category_id INTEGER REFERENCES tag_categories(id) ON DELETE SET NULL,
    PRIMARY KEY(service, id)
) WITHOUT ROWID;
-- When a whole list was last read from a service, so that it isn't read again every time.
CREATE TABLE service_lists(service TEXT NOT NULL, what TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(service, what)) WITHOUT ROWID;
