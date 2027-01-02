# Stash filter coverage in Alcova

Audit for [#6](https://github.com/mrx-31415/alcova/issues/6) against Stash
`2179973363b91c67f7168366a50d6e06ebbbd107` and the Alcova implementation before [#46](https://github.com/mrx-31415/alcova/issues/46). The operator notes below include the #46 fix.
The [pinned schema](https://github.com/stashapp/stash/blob/2179973363b91c67f7168366a50d6e06ebbbd107/graphql/schema/types/filters.graphql)
defines the input inventory. The [pinned list models](https://github.com/stashapp/stash/tree/2179973363b91c67f7168366a50d6e06ebbbd107/ui/v2.5/src/models/list-filter)
define the criterion and sort choices. The [pinned SQLite handlers](https://github.com/stashapp/stash/tree/2179973363b91c67f7168366a50d6e06ebbbd107/pkg/sqlite)
define what those inputs execute. UI here means a criterion registered in the pinned list model, including choices that may be hidden by settings. API means no corresponding list choice was found. Rows with several names apply to each named input.

On the Alcova side, [storage](../../server/migrations/001.sql),
[scene fields](../../server/src/scenes.rs), [execution](../../server/src/index.rs),
[performer queries](../../server/src/performers.rs), [tag cards](../../server/src/tags.rs),
[filter controls](../../server/web/src/lib/filter.ts), [import](../../server/src/filters.rs)
and [saved-filter application](../../server/web/src/lib/saved.ts) are separate evidence.
**Exact** describes the indicated subset of an operand. **Partial** means the rows, values, units or operators can differ.
**Missing operator**, **missing UI**, **missing query**, and **missing data** identify different gaps.
**Out of scope** means an unsupported entity or legacy feature, with no parity work proposed here.
In the import column, **none** means the translator rejects the key. **Emits** describes the output of the translator. Application can still fail.

## What to review first

The next product step is the advanced filter editor in [#47](https://github.com/mrx-31415/alcova/issues/47).
Keep the existing quick filters. Make working fields discoverable in a typed condition picker.
Then check that these diagnostics preserve their meaning when saved and reopened.

| Question you want to ask | What must be clear in the interface |
| --- | --- |
| Which files in a folder have no known codec? | An unknown codec, an unavailable file and an alternate file mean different things. Start with the played file. |
| Which organized scenes are still missing metadata? | Combine the organized flag with missing-value checks and show the actual conditions applied. |
| Why does a performer filter return this scene? | With a single performer group, one person must satisfy all conditions. Different people cannot supply separate matches. |
| Why does a saved filter show no matches? | Distinguish zero matches from an invalid condition or failed request. Preserve an imported condition that the editor cannot change. |

Review the proposed [gap order](#gap-order-and-measurement) against the investigations you do most.
Use the inventory and fixture requests below when a particular operator or compatibility claim needs checking.

## Operand semantics

| Stash input or operand | Pinned semantics and Alcova coverage |
| --- | --- |
| String | `EQUALS` / `NOT_EQUALS` use SQL LIKE in the shared scalar handler. `INCLUDES` / `EXCLUDES` use string search. `IS_NULL` / `NOT_NULL` commonly include trimmed empty text. Regex has its own positive and negative null behavior. Path splits directory and basename, and URLs/codecs have specialized handlers. Alcova has literal case-folded title/path matching and SQLite substring for details. FTS `q` is word-prefix search. There is no regex operand. |
| Int, float, date, timestamp | `EQUALS`, `NOT_EQUALS`, `GREATER_THAN`, `LESS_THAN`, inclusive `BETWEEN`, `NOT_BETWEEN`, `IS_NULL`, `NOT_NULL`. Stash date null also accepts empty dates, SQL negative numeric comparisons exclude NULL, and timestamp values are strings. Alcova numeric bounds also accept `gte/lte`. Its generic `not` includes missing values when the positive comparison fails. Scene dates accept strings including bare years, while timestamps compare Unix seconds. Stash duration/frame-rate handlers use integer criteria on video values, with explicit rounding for frame rate. |
| Multi, hierarchical multi, hierarchical count | ID lists, exclusions, inclusive/exclusive membership, all-of and null checks where the specific handler supports them. Some handlers also implement equals/not-equals with operand-specific meanings. Hierarchy takes a finite depth or a negative depth for all levels. Count bounds apply to the related count at the requested depth. Alcova tags/studios can expand all descendants; performer IDs are flat. Repeated singleton `any` gives all-of and `not` gives exclusion. Counts, exact set equality and finite depth need separate parity. |
| Boolean, presence selector | Boolean fields have no modifier. String presence selectors accept field-specific keys or true/false strings for `has_markers`. Alcova represents presence with `is_null`, its negation or counts. Distinguish zero count, absent link, NULL field, empty text and a linked file marked missing. |
| Resolution, orientation | Stash resolution uses named buckets of the smaller dimension and eq/ne/lt/gt. Orientation is a modifier-free list over width <, = or > height. Alcova's UI threshold and numeric API use the played file's height. |
| Gender, circumcision | Gender accepts a scalar or list, and circumcision a list. Their enum handler supports matching, excluding and null checks where wired. Alcova PeopleQuery accepts gender lists and retains unknown gender. Circumcision is stored without a query. |
| Provider IDs | Singular `endpoint` / `stash_id` and plural `endpoint` / `stash_ids` apply the endpoint predicate within the ID matcher. Inspect the singular and plural handlers for equality and presence. Alcova can test a scene's endpoint membership, independent of ID and age of the link. |
| Fingerprints and duplication | Types and values belong to the same file. `hashes` has optional distance, and `phash_distance` has its own modifier and distance rules. Duplication has separate phash, URL, provider ID and title flags on scenes; files have phash. Deprecated `duplicated` is a phash fallback and duplication `distance` is documented as unimplemented. Alcova stores typed values and has no filter operand for them. |
| Custom field | One named field plus a value list and modifier. The [Stash handler](https://github.com/stashapp/stash/blob/2179973363b91c67f7168366a50d6e06ebbbd107/pkg/sqlite/custom_fields.go) dispatches on value shape and modifier. Alcova has generic typed storage and no custom-field query. |
| Recursive filter | Stash accepts one of `AND`, `OR`, `NOT` per object. A nested relationship matches a linked row satisfying the nested criteria, subject to join and empty-filter handling. Alcova scene and moment Boolean nodes take lists for `all/any` and a single child for `not`, with depth below 20. They form two-valued sets then intersect with caller visibility. The editor supports OR across sets of AND conditions and individual exclusions. Arbitrary groups can be carried as a saved condition but have no general editor. |

For a specific operand, check its handler before interpreting the shared enum. The enum is a vocabulary shared across types. For example, string regex support does not imply regex on numeric, ID list or resolution inputs.

## Scenes — 62 inputs

| Stash field(s) | Stash surface | Alcova storage and runtime/UI | Saved import |
| --- | --- | --- | --- |
| `AND`, `OR`, `NOT` | API | Partial. Native `all/any/not`, limited editor and different null complements. | none |
| `id` | API | Partial. `scenes.id`, API list membership only, missing numeric operators and UI. | none |
| `title` | UI | Partial. `scenes.title`; API eq/contains/NULL, title in search. Missing direct criterion and regex. Sort can use path for NULL title. | Emits `title`; negative null and LIKE semantics differ. |
| `code`, `director` | UI | API/UI contains, whole text and missing; blank counts as missing. No regex. | Emits contains, equality and null. |
| `details` | UI | Partial. Stored; FTS and API contains/NULL. Equality is unsupported and has been removed from the advertised operators by #46. | Emits `details`; eq fails preflight. |
| `oshash`, `checksum`, `phash`, `phash_distance` | UI for oshash, checksum and distance; legacy phash API | `fingerprints` (checksum is MD5 in Stash); missing query/UI. | none |
| `path` | UI | Partial. API played-file path eq/contains; FTS includes file words. Missing direct criterion, alternate files, and a path NULL predicate. #46 removed that unsupported operator from the catalog. | Emits `path`, subject to these differences. |
| `file_count` | UI | API/UI `file_count`: files the person can see, also missing ones. | none |
| `rating100`, `o_counter`, `play_count`, `last_played_at`, `resume_time` | UI | Partial. `ratings/history/progress` are per caller. API `my.rating/my.sparks/my.plays/my.last_played/my.resume`. UI rating range and zero plays. Last-played and resume defaults/units differ from a Stash translation. | Emits all except `resume_time`. Timestamp strings require conversion. |
| `organized` | UI | Exact for explicit booleans. Stored; API `organized eq`; missing UI. | Emits `organized eq`. |
| `duplicated` | UI | Fingerprints, title, links and external IDs stored; missing duplicate query/UI and visible-only duplicate grouping. | none |
| `resolution` | UI | Partial. Played file height numeric filter and minimum height UI. Missing Stash buckets and short-side computation. | none |
| `orientation` | UI | API/UI `orientation` for the file that plays: any of `landscape`, `portrait` and `square`, or not known. | none |
| `framerate`, `bitrate`, `video_codec`, `audio_codec` | UI | API/UI for the file that plays: `frame_rate`, `bit_rate`, and codecs chosen whole from those there are. A silent file is `none`, one that wasn't read is unknown. | Emits bitrate ranges, and codecs that equal a word. Frame rate and part of a codec's name none. |
| `duration` | UI | Partial. Played-file seconds API, minute bins in UI; alternate files and Stash integer operand handling can differ. | Emits `duration`. |
| `has_markers` | UI | Partial. API `moments eq 0` or `gt 0` on count, missing UI. | none |
| `is_missing` | UI | Partial. API title/details/date/studio/performers/tags/cover; UI date/studio/performers/tags and Alcova-specific file availability. Stash also checks URL, galleries, group/movie, production date, Stash ID, phash, code, director and rating. | Emits title/date/studio/performers/tags/cover/details; shared allowlist also admits fields the scene evaluator cannot use. |
| `studios` | UI | Partial. `studio_id` and parent tree; API and UI membership, UI expands descendants. Missing finite depth and standalone studio page. | Emits `studio` for supported membership, depth 0 or -1. |
| `movies`, `groups`, `galleries` | UI including legacy movies option | Out of scope. Missing entity tables and pages. | none |
| `tags` | UI | Partial. `scene_tags/tag_parents`; API and UI membership incl. descendants. Missing finite depth and Stash set equality. | Emits `tags` membership. |
| `tag_count`, `performer_count` | UI | API/UI ranges over direct links; tags below aren't counted. | Emits both. |
| `performer_tags`, `performer_favorite` | UI | API/UI `performers.tags`, with all below them or not, and private `my.favorite_performer`. No finite depth. | none |
| `performer_age` | UI | Partial. API `age_at_scene` and UI same-performer age range use release date. Stash prefers production date when present, and compares whole years. | Emits `age_at_scene`; no null operand. |
| `performers` | UI | Partial. `scene_performers`; flat API and UI membership, all-of and exclusions via Boolean groups. | Emits `performers` membership. |
| `stash_id_endpoint`, `stash_ids_endpoint`, `stash_id_count` | UI for singular and count; plural API | Partial. `external_ids`; API/UI `services` with chosen services or none, and `service_count`. Missing ID and updated-time predicates. | Singular endpoint-only presence emits `services`; plural/count none. |
| `url` | UI | API/UI `links`: part of an address, or none at all. No regex. | none |
| `captions` | UI | Partial. `captions` says whether files are beside the played file, as of the last scan. Which language cannot be asked. | none |
| `interactive`, `interactive_speed` | UI | Missing data and query/UI. | none |
| `play_duration` | UI | Accumulated playback seconds per caller: `my.watched`, and `my.watched_part` in percent of the length. | none |
| `date` | UI | Exact for valid date equality and inclusive bounds; UI year bins. Partial on negative/null behavior and blank values. | Emits `date`. |
| `production_date` | UI | API/UI by day, apart from the release date. A year or month counts as its start. | Emits `production_date`. |
| `created_at`, `updated_at` | UI | Partial. Stored as Unix seconds; API numeric comparison/sort. Missing UI predicates. | Emits field as given; typical Stash timestamp strings fail numeric comparison. |
| `galleries_filter`, `movies_filter`, `groups_filter` | API | Out of scope. Gallery and group/movie entities absent. At the pin the scene handler reads `MoviesFilter` through the group handler; it has no `GroupsFilter` branch. | none |
| `performers_filter` | API | Partial. One `performer` node correlates age, height, cup, hips and selected facts. General nested PeopleQuery, tags, relationships and full Boolean operand parity are missing. | none |
| `studios_filter`, `tags_filter`, `markers_filter` | API | Links stored; no general nested predicate. Membership and moment counts are narrower. | none |
| `files_filter` | UI only for Folder, emitted as `files_filter.parent_folder`; remaining nesting API | `scene_files/files/folders` stored; missing same-file nested query/UI. Played-file filters are projections. | none |
| `custom_fields` | UI | Performers and scenes are filtered on them, as `custom` and `custom:` with the name. | none |

## Scene markers — 11 inputs

| Stash field(s) | Stash surface | Alcova storage and runtime/UI | Saved import |
| --- | --- | --- | --- |
| `tags` | UI | Partial. `markers.tag_id` plus `marker_tags`; API and UI moment tags with all-descendant expansion. | Emits `tags`. |
| `scene_tags` | UI | `scene.tags`; API and UI membership incl. descendants, and missing in the API. Unprefixed `tags` means moment tags. | Emits `scene.tags`. |
| `performers`, `scenes` | UI | Partial. Parent performers via unprefixed `performers` with membership UI; parent-ID membership via API `id`. | Emits `scene.performers` (rejected at runtime); `scenes` none. |
| `duration`, `created_at` | UI | Partial. `moment.length` is end minus start and NULL for point markers. `moment.created_at` uses numeric seconds. UI length and end presence; creation by day in UI. | Emits unprefixed names; queries parent duration/creation time when values parse. |
| `updated_at` | UI | Missing marker update timestamp. Unprefixed field resolves to the parent scene. | Emits unprefixed `updated_at`; wrong scope. |
| `scene_date`, `scene_created_at`, `scene_updated_at` | UI | Partial. API inherited unprefixed `date/created_at/updated_at`; UI year range only. | none |
| `scene_filter` | API | Partial parent predicates via unprefixed leaves and `performer`; no explicit nested parent scope that can include parent tags. Boolean nodes are native to Alcova moments. | none |

## Performers — 54 inputs

| Stash field(s) | Stash surface | Alcova storage and runtime/UI | Saved import |
| --- | --- | --- | --- |
| `AND`, `OR`, `NOT` | API | Missing. PeopleQuery combines typed fields by AND. | none |
| `name`, `aliases` | UI | Partial. Stored; combined name/alias substring search in API/UI. Missing isolated modifiers. | Emits `name` but browser rejects condition; aliases none. |
| `disambiguation`, `details`, `measurements`, `penis_length`, `circumcised` | UI | Stored. Missing equivalent query/UI; parsed measurement ranges cover separate operands. | Emits `details` but browser rejects condition; rest none. |
| `filter_favorites` | UI | Partial. Private favorites; API/UI favorites-only toggle. False means no constraint in PeopleQuery. | Applies true; false rejected as an imported condition. |
| `birth_year`, `death_year`, `birthdate`, `death_date` | UI | Full dates stored. API/UI age and alive are narrower derived queries; missing date/year operands. | Emits full date fields but browser rejects them; year fields none. |
| `age`, `height_cm`, `scene_count`, `rating100` | UI | Partial. API/UI inclusive numeric ranges; age is now or at death, counts are visible scenes, ratings are private. Nulls fail active ranges. | Applies eq/gt/lt/between via range conversion; rejects null/negation. |
| `ethnicity`, `country`, `eye_color`, `hair_color`, `fake_tits`, `weight` | UI | Partial. API/UI lists for ethnicity/country/eyes/hair/breast type and weight range. Missing text/enum modifiers and explicit null checks. | Emits `country` but browser rejects it; rest none. |
| `career_length`, `career_start`, `career_end` | Deprecated nonfunctional career_length API; dates UI | Partial. Dates stored; API/UI active-year overlap, no endpoint date comparison. | none |
| `tattoos`, `piercings` | UI | Partial. Text stored, API/UI presence booleans. Missing text contents and regex. | none |
| `gender` | UI | Partial. API/UI list membership, unknown retained and hidden-gender settings apply when omitted. | Attempts scalar compare; browser rejects it. |
| `is_missing` | UI | Partial. API/UI any of photo, birthdate and database link missing, their presence, alive and tattoo/piercing booleans; no selector for the other fields. | Emits selected null leaves, browser rejects them. |
| `tags`, `tag_count`, `tags_filter` | UI for membership/count; nested API | Partial. API/UI direct any-of tags. No finite depth, count, exclusion, all-of or nested tag query. | Emits `tags`; browser rejects it. Others none. |
| `marker_count`, `play_count`, `o_counter` | Marker count API; play/O UI | Reachable from scenes, markers and private history; missing aggregate query/UI. | Emits play/O fields; browser rejects them. Marker count none. |
| `image_count`, `gallery_count`, `groups`, `images_filter`, `galleries_filter` | Counts and groups UI; nested API | Out of scope. Missing related entity tables/pages. | none |
| `stash_id_endpoint`, `stash_ids_endpoint` | Singular UI; plural API | Partial. `external_ids`; API/UI `linked` boolean across all endpoints. | Singular emits endpoint condition; browser rejects it. Plural none. |
| `url`, `ignore_auto_tag` | UI | URLs stored without query/UI; ignore flag missing data. | none |
| `studios`, `performers`, `scenes_filter`, `markers_filter` | Studios UI; others API | Some joins via scenes exist; missing nested query/UI and image/gallery portions. | none |
| `created_at`, `updated_at`, `custom_fields` | UI | Stored; creation sort, missing predicates/UI. | Emits timestamps; browser rejects conditions. Custom fields none. |

## Tags — 34 inputs

| Stash field(s) | Stash surface | Alcova storage and runtime/UI | Saved import |
| --- | --- | --- | --- |
| `AND`, `OR`, `NOT` | API | Missing; tag page filters the full `GET /tags` cards locally. | none |
| `name`, `sort_name`, `aliases`, `description` | UI | Partial. Stored (`details` for description). Client search covers name/aliases together. No separate predicates, description search or sort-name control. | Emits name; tag page rejects predicates. Others none. |
| `favorite`, `ignore_auto_tag` | UI | Generic private favorites storage only, no tag favorite query/UI; ignore flag missing data. | Favorite emits but browser rejects it; ignore none. |
| `is_missing` | UI | Partial. Local category/tree/usage controls, no Stash missing-field selector. | none |
| `scene_count`, `performer_count`, `marker_count` | UI | Partial. Cards expose visible scene/performer/moment counts; scene total deduplicates all descendants. UI usage presets and ranges for direct scenes, scenes only below and moments; no finite depth. | Emits scene count only, with no hierarchy; tag page rejects predicate. |
| `image_count`, `gallery_count`, `movie_count`, `group_count`, `images_filter`, `galleries_filter`, `groups_filter` | Image/gallery/group counts UI, movie count and nested API | Out of scope. Missing related entities. | none |
| `studio_count`, `studios_filter` | Count UI; nested API | Missing direct studio-tag association. | none |
| `parents`, `children`, `parent_count`, `child_count` | UI | Partial. Stored tree and edges on cards, local roots/loose/several-parents presets, and anywhere below or above chosen tags. No count of parents or children. | Emits parents/children membership; browser rejects it. Counts none. |
| `stash_id_endpoint`, `stash_ids_endpoint` | Singular UI; plural API | Links stored; missing list predicate/UI. | Singular emits endpoint condition; browser rejects it. Plural none. |
| `scenes_filter`, `performers_filter`, `markers_filter` | API | Relations and counts available, missing nested predicates/UI. | none |
| `created_at`, `updated_at`, `custom_fields` | UI | Stored; missing query/UI. | Emits timestamps but tag page rejects predicates. Custom fields none. |

## Files, video files and folders — 22, 11 and 14 inputs

Stash exposes `findFiles` and `findFolders` with `FindFilterType`. Video-file criteria are nested. Folder selection in the scene list uses the file's parent-folder operand and queries the folder picker. None of these families has an Alcova list/query route or saved-filter mode. A played file can appear on a scene and folder selection exists in Settings.

| Family | Stash field(s) | Stash surface | Alcova storage and runtime/UI |
| --- | --- | --- | --- |
| File | `AND`, `OR`, `NOT` | API | Missing linked-file Boolean scope. |
| File | `path`, `basename`, `dir`, `parent_folder` | Nested parent_folder UI; others API (scene Path is separate) | `files.name/folder_id`, `folders.path`. Played-file path API is partial; no same-file or folder predicate. |
| File | `zip_file`, `image_file_filter`, `image_count`, `gallery_count`, `images_filter`, `galleries_filter` | API | Out of scope. No archive membership, image-file or gallery model. Follow `ImageFileFilterInput`, `ImageFilterType`, `GalleryFilterType` for the upstream branches. |
| File | `missing_since`, `mod_time`, `created_at`, `updated_at` | API | `missing_since/mtime_ns/added_at` stored; no general file update time. Scene file presence is boolean and checks the played file, with no age or timestamp query. |
| File | `duplicated`, `hashes` | API | `fingerprints` stored; no query/UI for fingerprint presence, equality groups or distance. |
| File | `video_file_filter`, `scene_count`, `scenes_filter` | API | Video properties on files, scene association in `scene_files`. Each file can link to at most one scene in this schema. Missing nested query and count. |
| Video file | `resolution`, `orientation`, `framerate`, `bitrate`, `format`, `video_codec`, `audio_codec`, `duration` | API nesting; several have scene-list equivalents | `files.width/height/frame_rate/bit_rate/container/video_codec/audio_codec/duration`. Played height/duration partial, others missing queries even where shown on scene detail. |
| Video file | `captions` | API nesting; scene-list equivalent | Partial, for the played file only: with or without. |
| Video file | `interactive`, `interactive_speed` | API nesting; scene-list equivalents | Missing data and query/UI. |
| Folder | `AND`, `OR`, `NOT`, `path`, `basename`, `parent_folder` | API; picker browses folder paths | Path belongs to a root; ancestry and basename derived from path rather than parent FK. Settings picker is a directory browser. Missing stored-folder query. |
| Folder | `zip_file`, `gallery_count`, `galleries_filter` | API | Out of scope. Archive and gallery entities absent. |
| Folder | `missing_since`, `mod_time`, `created_at`, `updated_at` | API | `mtime_ns` stored; no folder missing/created/updated timestamps. Scan reachability has separate semantics. |
| Folder | `files_filter` | API | File-to-folder link stored, missing correlated folder query. |

The file handlers execute nested video criteria on the joined file. The scene handler also joins `files_filter` directly. Keep matching and missing checks keyed by file ID. Flat scene media operands and recursive branches still need their own join/null assertions. A SQL membership query over alternative files cannot replace the played-file projection. Similarly, a nested performer match cannot be split into two scene-level existence tests.

## Studios — 29 inputs

Studios exist in storage and are shown on scene cards/details and as a scene facet. Alcova has no standalone Studios query or page.

| Stash field(s) | Stash surface | Alcova storage and runtime/UI | Saved import |
| --- | --- | --- | --- |
| `AND`, `OR`, `NOT` | API | Missing studio query. | none |
| `name`, `details`, `parents`, `aliases`, `child_count` | UI | Stored (`parent_id` and generic aliases). Scene name search/facet and descendant matching cover part of this data. No studio predicates or child-count query. | Emits name/details/parents; no destination. Others none. |
| `stash_id_endpoint`, `stash_ids_endpoint`, `url` | Singular and URL UI; plural API | Generic external IDs and links stored; missing studio predicates. | Singular emits endpoint condition; no destination. Others none. |
| `tags`, `tag_count` | UI | Missing direct studio-tag data. | Emits tags; no destination. Count none. |
| `is_missing`, `rating100`, `favorite`, `ignore_auto_tag`, `organized` | UI | Missing studio criteria. Details/picture and generic rating/favorite storage exist, ignore/organized data absent on studios. | Emits rating/favorite; no destination. Others none. |
| `scene_count`, `scenes_filter` | Count UI; nested API | `scenes.studio_id` and visible scene facets. Missing studio count ranges and nested queries. | Emits scene count; no destination. Nested none. |
| `image_count`, `gallery_count`, `group_count`, `images_filter`, `galleries_filter`, `groups_filter` | Image/gallery counts UI; others API | Out of scope. Related entities absent. | none |
| `created_at`, `updated_at`, `custom_fields` | UI | Stored; missing studio queries. | Emits timestamps; no destination. Custom fields none. |

Deep nested branches into groups (legacy movies), galleries and images are boundary entries. They have their own schema types and may recurse back into the audited families. Alcova has no corresponding entity model, so traversal through one of these branches is unavailable even when the final operand exists on an Alcova scene or performer.

## Sort and saved-filter application

Stash adds `created_at` and `updated_at` to each list model below. Its defaults are scene date,
marker title, and name for performers, tags and studios. `FindFilterType` also carries q,
pagination and sort direction.

| Family | Pinned Stash list sorts | Alcova UI and API |
| --- | --- | --- |
| Scenes | organized, date, production_date, file_count, duration, framerate, resolution, bitrate, last_played_at, resume_time, play_duration, play_count, interactive, interactive_speed, perceptual_similarity, performer_age, studio, title, path, rating, file_mod_time, tag_count, performer_count, random | UI date, created_at, my.rating, my.last_played, duration, title, random. API also updated_at, height, size, moments, organized, path, my.favorite, my.plays, my.o, my.resume. Numeric nulls go last. Seeded random is independent of Stash's ordering algorithm. |
| Scene markers | duration, title, seconds, scene_id, random, scenes_updated_at | Moments UI/API created_at, date, title, name, seconds, random. Title is parent scene title in Alcova; name uses moment title/tag fallback. |
| Performers | name, height, birthdate, tag_count, random, rating, penis_length, play_count, last_played_at, latest_scene, career_start, career_end, weight, measurements, scenes_duration, scenes_size | UI/API scenes, name, rating, age, height, added. API specifies direction; UI uses defaults and saved application accepts only that direction. Unknown sort on PeopleQuery falls back to scenes. Missing values on age/height/rating go last. |
| Tags | name, random, scenes_duration, scenes_size, galleries_count, images_count, performers_count, scenes_count, groups_count, scene_markers_count, studios_count | Client card sort name/scenes/total/moments. Name ascending, counts descending. No server sort contract for `GET /tags`. |
| Studios | name, tag_count, random, rating, scenes_duration, scenes_size, latest_scene | No standalone sort or list in Alcova. |
| Files, folders, video files | File API sorts created_at, id, path, random, missing_since, updated_at; folder API adds basename. No separate video-file sort surface. | No standalone sort. Scene path and size order the played file. |

`filters.rs` has a shared sort allowlist. It passes through date/created_at/updated_at/title/name/duration/birthdate/height/path/seconds, maps rating/play_count/last_played_at/o_counter to private fields and scenes_count to scenes, and parses `random_N` to a seed. Modes are scenes, performers, studios, tags and scene markers. This whitelist is wider than some destination sort sets and narrower than Stash. It carries q and direction, omits pagination, and synthesizes a default sort. Stash and Alcova search tokenize/query different fields. Check all of mode, criterion, sort, search and direction before calling the result lossless.

The hierarchy importer reads the saved UI shape `value.items/excluded/depth`, not raw GraphQL `value/excludes`. It accepts 0 or -1 and rejects references to left-behind tags on the guarded operands. Its compare branch wraps NOT_EQUALS/NOT_BETWEEN in Boolean negation. That can widen results with missing values. During migration, rejected translations appear in the left-behind report, while translated records can still fail page preflight. Scenes/Moments can carry valid API-only conditions as a named chip. Performers restore a small subset of translated leaves and Tags reject nonempty imported condition trees. Studio records can be stored but have no destination in the client. A native saved editor round-trip checks its reconstructed filter against the stored query before applying it.

## Reproduce the fixture checks

From the repository root, build the release binary using the [development notes](../development.md).
Generate and serve a fresh library. Use a new temporary directory for each run.

```sh
fixture=$(mktemp -d)
python3 server/fixtures/library.py target/release/alcova "$fixture/library"
target/release/alcova --data "$fixture/library/data" serve --listen 127.0.0.1:8631
```

Open the setup link printed by the server, choose a fixture name and leave the password blank for this loopback run.
The requests below use `http://127.0.0.1:8631/api/v1`. POST JSON with `Content-Type: application/json`
and `Origin: http://127.0.0.1:8631`. Compare IDs as sets unless testing sorts. In the compound examples,
`id any [4]` is shorthand for `{"field":"id","op":"any","value":[4]}`.

| Family | Query on the fresh fixture | Expected IDs, nulls and visibility |
| --- | --- | --- |
| Scene | POST `/scenes/query` with `{"filter":{"all":[{"field":"id","op":"any","value":[1,4,5,7,9,20,21,30]},{"field":"title","op":"is_null"}]}}` | `[7]`. In the same scope, `not(date gt "2009")` gives `[9]` because the missing date fails the positive comparison. Intersect with allowed libraries after evaluation, including negation. |
| Scene marker | POST `/moments/query` with `{"filter":{"all":[{"field":"id","op":"any","value":[4]},{"field":"moment.length","op":"is_null"}]}}` | `[40,41,42]`. Points have no end; an explicit end at the start would have length zero. Visibility follows scene 4. A `scene.tags` leaf asks for tags of scene 4, `tags` for those of the moment. |
| Performer | POST `/performers/query` with `{"gender":[],"sort":"name","height_cm":{"from":180}}` | `[3,6]`. The range excludes performer 4's unknown height. With restricted libraries, only performers with a visible scene remain, and displayed counts use those scenes. |
| Tag | GET `/tags`; select cards where `aliases` contains `Seaside`. | `[2]`. Empty aliases are an empty array, and zero uses are numeric zeros. For a restricted viewer, a tag needs a scene use either directly or below it. A scene using two descendants counts once in the parent total. |
| File | SQL A below. GET `/files` returns 404. | `[1]`. An absent fingerprint has no matching row. Match visibility via the associated scene and allowed roots before listing or counting. File 5's pathname is absent from disk at import but its `missing_since` is initially NULL. `file is_null` in the scene scope above returns `[]` until scan/index state records the absence. |
| Video file | SQL B below. | `[3]`. Read codec and dimensions from the same file row. Unknown height fails a numeric comparison. The same visibility rule as files applies. |
| Folder | SQL C below. GET `/folders` returns 404. | `[2]`. Match folder ID through the file FK. No linked file means no match; the folder table has no missing-since column. Scope via the root's library. |
| Studio | SQL D below. GET `/studios` returns 404. | `[2]`. Scene 9's NULL studio contributes nothing. In a scoped list, count only the scenes visible to the caller. |

The file, video, folder and studio SQL are fixture oracles and run against the disposable
Alcova database. They name the expected row grain for future nested predicates. The
example scope is the fixture's single library and unrestricted owner. For a restricted
oracle join through `folders → roots` and restrict `library_id`; for scene and studio
usage, start from the same allowed played-file roots as the index.

```sql
-- A: Exact recorded fingerprint
SELECT file_id FROM fingerprints WHERE type='oshash' AND value='0000000000000001';
-- B: Codec on the same row as the numeric media property
SELECT id FROM files WHERE video_codec='wmv2' AND height >= 720;
-- C: A single folder containing the selected file
SELECT d.id FROM folders d JOIN files f ON f.folder_id=d.id WHERE f.id=1;
-- D: Studio linked to a selected scene
SELECT DISTINCT st.id FROM studios st JOIN scenes s ON s.studio_id=st.id WHERE s.id IN (1,9);
```

| Edge case | Fixture check and expected result |
| --- | --- |
| Same performer | On scene 4, height ≥180 alone matches Felix (6), and Natural alone matches Edda (5). `{"performer":{"cm":[180,null],"in":{"type":["Natural"]}}}` returns no scene 4, while two separate performer nodes joined by `all` return scene 4. Unknown type satisfies neither positive membership nor a height band on its own. |
| Same file | Before testing an alternate-file matcher, add a second linked file to scene 1 with codec `wmv2` and height 2160. The played H.264 file has height 1080. The linked-file oracle for H.264 and height ≥2160 returns `[]`; the same conditions split across two EXISTS return `[1]`. Changing codec to `wmv2` in the correlated query returns `[1]`. The played-file index still sees 1080. |
| Duplicate | Give a file linked to scene 2 the same typed oshash value as file 1 in the disposable oracle. Duplicate grouping by `(type,value)` across distinct visible scene IDs returns `[1,2]`. Repeated join rows, two links within one scene, or two missing fingerprints must never produce a duplicate pair. A hidden scene must not make a visible scene appear in the duplicate results. |
| Stale provider link | Scene 1 has a fixture provider link updated on 2024-01-01. The API `services any ["https://example.com/graphql"]` returns `[1]`. SQL `external_ids` filtered by kind, endpoint and `updated_at < 1706745600` also returns item `[1]`. Absent IDs are different from stale and have no timestamp to compare. |
| Failed lookup | Fixture scene 20 is new, and 21–26 are looked up with no result. Those rows model a completed empty result. Add a synthetic error note to scene 21 to model a failed attempt and ask the diagnostic oracle for that note; it returns `[21]`, while endpoint absence still includes 20 and the looked-up rows. A null link alone cannot identify attempted, empty, errored or stale lookups. The app has separate lookup/run surfaces and no scene filter for these distinctions. |
| Advertised operators | POST `details eq` with text or `path is_null` to `/scenes/query`. Both return 400. After #46, neither operation appears in the field catalog. A rejected request has no result IDs. |
| Saved membership | GET `/me/filters` contains `At the beach`, with scene tag 2, `children: true`, date and descending order. POST its query to `/scenes/query` and compare against distinct scene IDs linked to tag 2 (a leaf in this fixture). Saved membership is owner-specific. |

For a repeatable alternate-file, duplicate and failed-lookup SQL oracle against a fresh fixture, stop the
server and use a transaction on its disposable database. Each SELECT below can be checked independently
of Alcova query code. Roll back so that other fixture verification starts with the original rows.

```sql
BEGIN;
INSERT INTO files(id,folder_id,name,size,mtime_ns,added_at,video_codec,height)
SELECT 1001,folder_id,'alternate.wmv',size,mtime_ns,added_at,'wmv2',2160 FROM files WHERE id=1;
INSERT INTO scene_files(file_id,scene_id) VALUES (1001,1);
SELECT DISTINCT sf.scene_id
FROM scene_files sf JOIN files f ON f.id=sf.file_id
WHERE sf.scene_id=1 AND f.video_codec='h264' AND f.height>=2160; -- []
SELECT DISTINCT sf.scene_id
FROM scene_files sf JOIN files f ON f.id=sf.file_id
WHERE sf.scene_id=1 AND f.video_codec='wmv2' AND f.height>=2160; -- [1]
SELECT s.id FROM scenes s
WHERE s.id=1
  AND EXISTS (SELECT 1 FROM scene_files sf JOIN files f ON f.id=sf.file_id
              WHERE sf.scene_id=s.id AND f.video_codec='h264')
  AND EXISTS (SELECT 1 FROM scene_files sf JOIN files f ON f.id=sf.file_id
              WHERE sf.scene_id=s.id AND f.height>=2160); -- [1], split-row control
UPDATE fingerprints SET value='0000000000000001' WHERE file_id=2 AND type='oshash';
WITH copies AS (
  SELECT f.type,f.value
  FROM fingerprints f JOIN scene_files sf ON sf.file_id=f.file_id
  WHERE sf.scene_id IN (1,2)
  GROUP BY f.type,f.value HAVING count(DISTINCT sf.scene_id)>1
)
SELECT DISTINCT sf.scene_id
FROM fingerprints f JOIN scene_files sf ON sf.file_id=f.file_id
JOIN copies c ON (c.type,c.value)=(f.type,f.value)
WHERE sf.scene_id IN (1,2) ORDER BY 1; -- [1,2]
UPDATE new_scenes SET note='Fixture provider timed out' WHERE scene_id=21;
SELECT scene_id FROM new_scenes WHERE note='Fixture provider timed out'; -- [21]
ROLLBACK;
```

## Gap order and measurement

Loopback measurements on the 150-scene fixture used 100 sequential requests per query
after one warm-up, including HTTP and response reading. Median / p95 in milliseconds
for scene missing-title was **1.69 / 2.14**, same-performer **1.61 / 2.05**, endpoint
membership **0.94 / 1.89**, moment length null **1.76 / 2.43**, performer height
**1.32 / 1.81**, and complete tag cards **1.16 / 1.61**. The scene and moment queries
used the fixture scopes above. This is a local baseline for existing paths. Missing
operators have no runtime to measure. The historical [release baseline](../../README.md#speed)
at 24,371 scenes reports 3.7 / 4.5 ms for four conditions and 3.3 / 5.5 ms for facets.
It uses different data and a different release.

| Order | Diagnostic value and cost evidence | Existing issues |
| --- | --- | --- |
| 1 | The field/operator contract is fixed by #46. Start with exposing metadata gaps and existing predicates. Existing indexed scene checks are the cheapest measured starting point. Control work can use those predicates, while details and count predicates need separate budget checks. | [#46](https://github.com/mrx-31415/alcova/issues/46), [#47](https://github.com/mrx-31415/alcova/issues/47), [#48](https://github.com/mrx-31415/alcova/issues/48), [#49](https://github.com/mrx-31415/alcova/issues/49), [#52](https://github.com/mrx-31415/alcova/issues/52) |
| 2 | Expose played-file properties and exact match/missing diagnostics. A played file is already joined into the index; alternate-file correlation and visible duplicate groups add different work and need measured budgets. | [#9](https://github.com/mrx-31415/alcova/issues/9), [#10](https://github.com/mrx-31415/alcova/issues/10), [#50](https://github.com/mrx-31415/alcova/issues/50), [#51](https://github.com/mrx-31415/alcova/issues/51), [#57](https://github.com/mrx-31415/alcova/issues/57) |
| 3 | Distinguish stale links, failed or empty lookups and private watch state. Endpoint membership has a baseline; provenance/state joins and per-user history work need separate measurements. | [#58](https://github.com/mrx-31415/alcova/issues/58), [#59](https://github.com/mrx-31415/alcova/issues/59) |
| 4 | Expand correlated performer and moment scope and tag hierarchy predicates. The existing correlation and card timings give entry points. Nested fan-out, deeper hierarchy and facets require synthetic scale tests. | [#53](https://github.com/mrx-31415/alcova/issues/53), [#54](https://github.com/mrx-31415/alcova/issues/54), [#55](https://github.com/mrx-31415/alcova/issues/55), [#56](https://github.com/mrx-31415/alcova/issues/56) |
| 5 | Broaden saved imports as destination predicates become executable, and evaluate bounded regex separately from literal text. Retain the browsing budget and compare ID sets with independent SQL. | [#60](https://github.com/mrx-31415/alcova/issues/60), [#61](https://github.com/mrx-31415/alcova/issues/61), [#62](https://github.com/mrx-31415/alcova/issues/62) |

Studio membership work can use scene facets before deciding on a page in [#13](https://github.com/mrx-31415/alcova/issues/13). Entities without storage remain outside this sequence. The listed gaps map to existing issues.

## Verification limits

The inventory was checked against the pinned GraphQL field names, and Stash behavior and
UI registration were inspected in source. No Stash UI or GraphQL server was run.
Fixture request and SQL checks cover representative cases rather than every operand
combination. The failed-attempt note and alternate-file cases are fixture oracles.
The timing run did not measure the missing queries or establish a production browsing budget.
