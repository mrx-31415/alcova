-- Where a scene's intro ends when someone said so, in seconds, or 0 when it has none. Goes before what a plugin says.
ALTER TABLE scenes ADD COLUMN intro REAL;
