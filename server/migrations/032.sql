-- Tags that are gone, and what each went into: asked for by plugins that keep things for a tag, and before a new tag gets its id.
CREATE INDEX tags_gone ON changes(item, run_id, after) WHERE kind='tag' AND field='gone';
