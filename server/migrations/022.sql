-- Whether captions are beside a video, so that scenes can be filtered by it. Not known until its folder is listed once.
ALTER TABLE files ADD COLUMN captions INTEGER CHECK (captions IN (0,1));
CREATE INDEX files_captions ON files (id) WHERE captions=1;
