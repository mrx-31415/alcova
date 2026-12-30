-- How sure a vision model was of what it said about a picture. Without one it gave none, or was asked before this.
ALTER TABLE picture_answers ADD COLUMN score REAL;
