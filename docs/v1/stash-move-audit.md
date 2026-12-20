# Stash move fidelity

Audit for [#18](https://github.com/mrx-31415/alcova/issues/18) against public main `1d2dc48` and the synthetic Stash schema at version 86. The shipped entry point is `alcova --data DATA move-from-stash DATABASE`. It previews counts, samples file sizes at mapped paths, and reports plugin tag candidates and picture warnings. `--start` copies the library into a directory without `alcova.db`. Public main has no selective importer or merge into an existing library. `--leave-tags` can exclude tags whose description contains the supplied text, case-insensitively.

## Identity and reporting

- Scene, performer, studio, tag, file, folder and marker IDs are copied by entity type. Roots, history rows and saved filters get new IDs. There is one new `Main` library and one administrator. The administrator receives ratings, favorites, play and O history, resume data and saved filters. External identifiers keep their endpoint and value, including when two items share the same identifier. The move has no identity matching step. Destination uniqueness constraints can stop the move, for example when two Stash roots map to the same destination path.
- Files remain at their mapped paths. The longest matching slash-delimited source prefix wins. Eligible alternate files remain linked and the Stash primary file wins if eligible. File checks in the preview are sampled size checks. The final path comparison checks the stored path against the mapping. A missing file on disk can pass the move. Automatic scanning starts disabled.
- The [move code](../../server/src/stash.rs) labels populated scalar fields and populated scene performer/tag relationships `stash` where it creates provenance. Empty fields can be filled during lookups. Original field-level authorship cannot be recovered. The [destination schema](../../server/migrations/001.sql) defines which duplicate values are accepted.
- A successful move keeps the complete SQLite copy in `DATA/archive/stash-*.sqlite` and writes a neighboring `stash-*.report.json`. The report has destination counts, comparison count, named omissions and counts of nonempty archive-only tables. Its row comparisons reuse the projections that wrote the destination. They check projected counts and set differences, paths, eligible primary-file selection, picture references, search row presence and SQLite integrity. They cannot detect an omitted source field or establish saved-query parity.

## Before and after

| Synthetic Stash input | Alcova result | Where it is reported |
| --- | --- | --- |
| Two saved filters named `Example`, two identical play events, and aliases `Alias`, `alias`, and an empty alias | `Example` and `Example (2)`, both events retained, one alias `Alias` | Saved-filter and history totals. Renaming and alias changes have no entries. |
| Scenes 41 and 42 share `example-id` at the same endpoint. Scene 41 and performer 41 share an internal ID. | Both external ID rows and both typed uses of ID 41 survive. | Two external IDs. No note about the conflict. |
| `/synthetic/media` and `/synthetic/media/nested` map to distinct local roots. Scene 41 has files 31 and 32. | Both paths resolve to their own destination roots. Both files are linked, and the primary is file 31. Mapping both roots to one destination instead fails with `UNIQUE constraint failed: roots.path` and leaves no final database. | Folder preview, moved file count, error on collision. |
| Non-video file 33 and video file 34 inside an archive. File 34 is the only file on scene 42. File 31 has fractional mtime and interactive video metadata. | Files 33 and 34 are absent. Scene 42 survives without a playable file. File 31 loses the fractional mtime and interactive metadata. | Preview counts three video rows and the move counts two files. No omission entries identify the files, links or metadata. |
| `Unsupported` uses `file_count`. `Wrong shape` stores its conditions inside a JSON array. | Both are skipped. The UI options on the first `Example` are absent. | `left_behind.saved filters` lists `Unsupported: file_count` and `Wrong shape: its conditions have an unexpected shape`. |
| One group | One group row remains in the SQLite archive. | `archived.groups` is `1`. |

The fixture gives 28 successful comparisons. Repeating the successful command against the same directory exits with `DATA/alcova.db already exists, and the move needs an Alcova without a library. Give it another folder with --data, or remove that file if there is nothing in it yet` (`DATA` stands for the path). The destination database and the source SQLite file stay byte-for-byte identical after the repeat.

## Unsupported and omitted data

The report lists unsupported source tables with rows, such as groups, galleries, images and their relationship tables. It also names excluded tags, missing picture hashes under the failure threshold, rejected saved filters, and performer measurements retained only as raw text. Missing pictures can instead abort the move when at least 20 picture rows exist and more than 5% are missing. Stored Stash preview videos, sprites, generated marker assets, configuration and plugin files stay outside this database-and-pictures workflow. The SQLite archive includes blob metadata and embedded blobs. External blobs are only available if copied from the supplied picture folder or retained separately. The [filter translator](../../server/src/filters.rs) flags unsupported modes, criteria, operators, sorts, depths and some references to excluded tags. See the [Stash filter reference](stash-filter-reference.md) for query semantics that need separate verification.

The report does not enumerate these omissions or normalizations:

- **Files and folders.** Non-video files, archive-contained files and folders, and the excluded files' fingerprints and scene assignments are absent. The primary-file check has no eligible row to compare for a scene whose Stash primary file was excluded. File update times, folder timestamps, file modification subsecond precision, `interactive` and `interactive_speed` are omitted. Alcova derives basenames from folder paths and stores the played file rather than Stash's original per-link primary flags.
- **Ratings, progress and settings.** Only ratings from 1 through 100 are copied. NULL/zero-only progress makes no row and a missing progress component becomes zero on a retained row. Stash's `ignore_auto_tag` flags, studio `organized` flag and marker update times are omitted. Source row IDs for history and saved filters are absent.
- **Text, dates and links.** Selected empty strings and zero height/weight normalize to NULL. Dates keep their declared precision and lose the padding characters. Timestamps reduce to Unix seconds. Fingerprints become text (fixed-width hexadecimal for `phash`). Blank URL strings disappear. Remaining URLs are renumbered by source position, then by URL. Blank aliases disappear and case variants collapse per item. Identical marker-to-tag links collapse.
- **Effects of leaving tags or pictures behind.** A named excluded tag can also remove hierarchy edges, scene/performer/marker links, aliases, external IDs, custom fields and favorites, and clear a marker's primary tag. A missing picture hash can clear an item's picture or cover. The report lists the names or hashes but does not identify their affected rows.
- **Saved filter presentation and semantics.** `ui_options`, extra find options outside `sort`, `direction` and `q`, and labels in relationship operands are omitted. A filter whose conditions aren't an object, or whose membership items aren't a list, is skipped and reported. Missing or wrongly typed find options can silently default. The translator does not execute the query or check every referenced ID and field against the destination page. A stored filter can therefore fail at execution, match a different set, or lose its original sort or conditions without an import warning.
- **Source metadata outside the projection.** `archived` works at table granularity. Additional columns in any recognized table can be omitted without an entry, and `schema_migrations` remains archive metadata. Source provenance is replaced by the importer’s `stash` attribution on eligible fields. Preexisting destination pictures can be reused by filename without rechecking their content.

The fixture verifies the rows in the table and the repeat refusal. Other mapping and reporting observations come from inspection of the Stash projection, translator and destination constraints. Newer Stash schemas, real-world sources, saved-query result equivalence, picture copy on this fixture, and runtime media playback were not tested.

## Minimum information for a future wizard

- State the supported source version, the fresh-destination requirement, the owner of the personal data and which data stays in the archive or outside the move.
- Before writing, show per-kind counts and excluded rows, check each resolved destination path for conflicts, and report conflicts with the original IDs and endpoint. For any future selective import, show each row's dependency and identity decisions before committing.
- Show lost, normalized or defaulted fields and affected items, including links behind any excluded tag or file. Validate stored filters against the target page and report discarded criteria and presentation options separately from complete rejection.
- After writing, retain the archive location, keep/drop/conflict totals and item-level results. Explain what happens if the same source is run again.

## Reproduce

From the repository root, set `ALCOVA` to an absolute path to the built binary. Run the following in a POSIX shell with `sqlite3` installed. It creates a fresh synthetic SQLite source and two tiny placeholder files under a temporary directory. The command samples file sizes and does not play or decode the files.

```sh
set -eu
work=$(mktemp -d)
printf 'Fixture directory %s\n' "$work"
mkdir -p "$work/outer" "$work/inner"
printf abc > "$work/outer/a.mp4"
printf def > "$work/inner/b.mp4"
sqlite3 "$work/stash.sqlite" < server/fixtures/stash.sql
sqlite3 "$work/stash.sqlite" <<'SQL'
INSERT INTO schema_migrations VALUES(86);
INSERT INTO folders(id,path) VALUES(10,'/synthetic/media'),(20,'/synthetic/media/nested');
INSERT INTO files VALUES
  (31,'a.mp4',NULL,10,3,'2024-01-01T00:00:00.123Z','2024-01-01T00:00:00Z',NULL),
  (32,'b.mp4',NULL,20,3,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',NULL),
  (33,'still.jpg',NULL,10,3,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',NULL),
  (34,'packed.mp4',99,10,3,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z',NULL);
INSERT INTO video_files(file_id,duration,interactive) VALUES(31,60,1),(32,30,0),(34,15,0);
INSERT INTO scenes(id,title,organized,created_at,updated_at) VALUES
  (41,'Example A',0,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z'),
  (42,'Example B',0,'2024-01-01T00:00:00Z','2024-01-01T00:00:00Z');
INSERT INTO performers(id,name,created_at,updated_at)
  VALUES(41,'Example Person','2024-01-01T00:00:00Z','2024-01-01T00:00:00Z');
INSERT INTO scenes_files VALUES(41,31,1),(41,32,0),(42,34,1);
INSERT INTO scene_stash_ids VALUES
  (41,'https://metadata.example','example-id','2024-01-01T00:00:00Z'),
  (42,'https://metadata.example','example-id','2024-01-01T00:00:00Z');
INSERT INTO performer_aliases VALUES(41,'Alias'),(41,'alias'),(41,'');
INSERT INTO scenes_view_dates VALUES(41,'2024-01-02T00:00:00Z'),(41,'2024-01-02T00:00:00Z');
INSERT INTO groups VALUES(91,'Example Group');
INSERT INTO saved_filters VALUES
  (1,'Example','SCENES','{"sort":"date"}','{}','{"example":true}'),
  (2,'Example','SCENES','{"sort":"date"}','{}',NULL),
  (3,'Unsupported','SCENES','{}','{"file_count":{"modifier":"EQUALS","value":2}}',NULL),
  (4,'Wrong shape','SCENES','{}','[{"title":{"modifier":"EQUALS","value":"Example A"}}]',NULL);
SQL
cp "$work/stash.sqlite" "$work/input-copy.sqlite"
move() {
  "$ALCOVA" --data "$work/out" move-from-stash "$work/stash.sqlite" \
    --map "/synthetic/media=$work/outer" --map "/synthetic/media/nested=$work/inner" "$@"
}
move
test ! -e "$work/out"
move --start
cmp "$work/input-copy.sqlite" "$work/stash.sqlite"
cp "$work/out/alcova.db" "$work/first.db"
if move --start > "$work/repeat.log" 2>&1; then
  exit 1
fi
grep -F 'already exists, and the move needs an Alcova without a library' "$work/repeat.log"
cmp "$work/first.db" "$work/out/alcova.db"
cmp "$work/input-copy.sqlite" "$work/stash.sqlite"
sqlite3 -header -column "$work/out/alcova.db" <<'SQL'
SELECT id,title,file_id FROM scenes ORDER BY id;
SELECT id,name FROM performers;
SELECT item,id,service FROM external_ids ORDER BY item;
SELECT r.path,d.path,f.id,f.name,f.mtime_ns FROM files f
  JOIN folders d ON d.id=f.folder_id JOIN roots r ON r.id=d.root_id ORDER BY f.id;
SELECT alias FROM aliases;
SELECT count(*) AS plays FROM history WHERE what='play';
SELECT name,query FROM saved_filters ORDER BY id;
SQL
cat "$work"/out/archive/*.report.json
if "$ALCOVA" --data "$work/collision" move-from-stash "$work/stash.sqlite" \
  --map "/synthetic/media=$work/outer" --map "/synthetic/media/nested=$work/outer" \
  --start > "$work/collision.log" 2>&1; then
  exit 1
fi
grep -F 'UNIQUE constraint failed: roots.path' "$work/collision.log"
test ! -e "$work/collision/alcova.db"
```
