# Filtering for investigation

**Product goal.** A user investigating an unexpected result can start from the list they are on, combine precise
conditions, isolate the condition that changed the result and save the investigation for later. Frequent filters
stay one click away. Advanced filtering makes the rest searchable by field name, related object and operator.
Users should not need SQL, JSON or a new screen for each question.

This is a proposal. See the [roadmap](roadmap.md#open-issues) for owners' starting points,
prerequisites and model choices. The examples below are acceptance scenarios for future work.

## What success looks like

| Investigation | Fixture that distinguishes correct behavior | Packages |
|---|---|---|
| Why did a saved filter stop finding this scene? | One condition excludes the expected scene. Disable and restore it without changing the saved definition. Show a failed request separately from zero matches. | F2–F4 |
| Which files were scanned but lack media information? | Under one relative folder, find files that are present and have unknown bitrate or codec. A missing file and a known value of zero give different results. | G3, G4, F5, F6 |
| Is the file I play the one matching my filters? | One scene has MP4/HEVC and MKV/H.264. A single linked file must meet both MP4 and H.264. This scene fails. Switching to played file checks only the selected file. | F6 |
| Which organized scenes have incomplete metadata? | Require organized and either missing director or zero performers. Undo a correction and the scene returns. | F7 |
| Which performer is responsible for a match? | Country matches one performer and a tag matches another. A single performer group fails. Two independent groups succeed. | F8, F9 |
| Why does a tag look unused? | A parent with no direct scenes has a child in two scenes and a moment tagged independently. Show direct, inherited and moment counts separately. | F10, F11 |
| Which moments differ from their scene? | A parent scene has tag A. Only one of its two moments lacks A. Return that moment alone. | F11 |
| What needs a new lookup? | Separate never attempted, unresolved suggestions, no match and a service outage. Unknown status remains unknown. No lookup is triggered by filtering. | F13, G8 |
| Which duplicates can I safely review? | A matching fingerprint on a hidden file cannot make a visible file appear duplicated. Do not equate perceptual similarity with exact identity. | F12 |
| Why is a scene marked watched? | Compare play count, total time and resume position for the current account only. Replaying a section can make watched time exceed duration. | F14 |
| Did the move preserve a complicated filter? | One unsupported clause inside a negated group rejects the entire translation and reports why. No partial import. | F15 |

## Stash baseline

The comparison uses Stash revision `2179973363b91c67f7168366a50d6e06ebbbd107`.
Read the [GraphQL inputs](https://github.com/stashapp/stash/blob/2179973363b91c67f7168366a50d6e06ebbbd107/graphql/schema/types/filters.graphql)
alongside the [list filter definitions](https://github.com/stashapp/stash/tree/2179973363b91c67f7168366a50d6e06ebbbd107/ui/v2.5/src/models/list-filter).
The counts include logical entries and nested inputs. They measure schema breadth, not the number of visible controls.
The full field-by-field comparison belongs to [F](https://github.com/mrx-31415/alcova/issues/6).

| Stash input | Entries | Examples that a parity audit must distinguish |
|---|---:|---|
| SceneFilterType | 62 | Content, IDs, file facts, counts, related filters, custom fields, playback and production dates |
| PerformerFilterType | 54 | Aliases, attributes, date ranges, service IDs, related entities and counts |
| SceneMarkerFilterType | 11 | Marker-specific data, parent scene dates, tags and nested scene criteria |
| TagFilterType | 34 | Parent and child counts, hierarchy, usage, aliases and linked metadata |
| StudioFilterType | 29 | Parents, aliases, children, relationship counts and external identity |
| FileFilterType | 22 | Missing since, modification time, linked entities, duplicates and fingerprints |
| VideoFileFilterInput | 11 | Format, rates, codecs, captions, orientation and interactive metadata |
| FolderFilterType | 14 | Path, parent, timestamps, missing state and related files |

Audit each applicable modifier, including equality, ordering, inclusion, exclusion, ranges, nulls and patterns.
A modifier present in the enum may be invalid for a particular input. Record exact semantics before translating.
A sort option alone does not establish a predicate. Treat custom values, additional entities, regex and similarity
as distinct feasibility questions. A missing value in the database, a field Alcova has never ingested and a value
hidden from this viewer must never be treated as interchangeable.

## Existing foundations and gaps

- [Scene fields](../server/src/scenes.rs) describe operations and sortability. Verify each against
  [the evaluator](../server/src/index.rs) before exposing it. At `75f87dd`, `details.eq` was advertised but
  rejected, and `path.is_null` fell through to numeric lookup. F1 stopped advertising both: `details` offers `contains` and `is_null`, `path` offers `contains` and `eq`. A title can fall back to a filename for matching
  even when the stored title is missing. Test the behavior and label it accurately.
- [The API](v1/api.md) supports nested all, any, not and a same-performer condition. The
  [web editor](../server/web/src/lib/filter.ts) builds sets joined by OR. Each set requires all its conditions.
  Preserve that shortcut. Let an advanced user express an arbitrary supported tree without expanding every combination.
- [Saved filters](../server/web/src/lib/saved.ts) compare reconstructed queries with stored ones.
  Preserve old editor data and show unsupported subtrees as intact, read-only conditions when safe. Reject an
  unexecutable query with a reason. Keep the last good results visibly distinct from a failed attempt.
- Cover size on scenes and their moments, and Photo size on performers, measure the longest side of the original
  in pixels. Both support inclusive bounds and sorting. A missing picture and a picture of unknown size have
  separate filters. Neither matches a numeric bound.
- [Performers](../server/src/performers.rs) already have a typed query. [Tags](../server/web/src/lib/tags.svelte.ts)
  filter the authorized list locally. Share labels, operations, keyboard behavior and reset semantics. Do not force
  these pages through the scene endpoint. Use separate scopes for a moment and its scene.
- [The schema](../server/migrations/001.sql) distinguishes the played file from all linked files.
  Test authorization before joining, counting, negating or projecting related rows. Check the same effective
  query in list results, facets, saved reloads and bulk selection previews. A filter must never initiate a repair.

## Delivery order

1. Run F and F1 independently. Capture current behavior, fix advertised operations and mark unsupported combinations.
2. Build F2 and F3 on the existing query tree. Test typed values, repeated fields and nested groups on mobile and desktop.
3. Pick the next field by the investigation it unblocks. G3 and G4 use the common editor. F9 and F10 can proceed
   separately after the audit. Serialize work on the same index and saved representation.
4. Use F4 for troubleshooting and F17 for regression testing. Compare results with independent SQL for two viewers.
   Include edits, rescans, stale requests, unknown values and a restricted library. Measure cold and warm runs.
5. For each gap F uncovers, link a tested capability, an issue or a documented reason to defer it.
   F16 evaluates pattern matching. F18 covers missing relationships and data that requires ingestion changes.
