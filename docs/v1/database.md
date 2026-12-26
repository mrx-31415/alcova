# Version 1: the database

The tables are in [`server/migrations/`](../../server/migrations). A complete Stash library (24,371 scenes) was moved into them
as a check: every count matched, no reference was broken, and it took about 2 seconds
([`move.py`](../../experiments/09-v1-schema/move.py)).

## Four groups of tables
1. **People and access:** people, sessions, API keys, libraries and who sees them.
2. **Files:** what is on disk, below a library's folders. Only the scanner writes here.
3. **The library:** scenes, performers, studios, tags and markers, shared by everyone who may see them.
4. **Personal:** ratings, favourites, history, progress and saved filters, always with a person.

## Choices worth knowing
- **Access comes from files.** A scene belongs to the libraries its files are in. Nothing is stored twice,
  and moving a file to another library changes who sees it.
- **Performers, tags and studios** are visible to someone who can see at least one scene they are on.
  Unused ones show only to people who may edit.
- **Unknown parts of a date are left out:** `2019`, `2019-04` or `2019-04-30`. They still sort correctly.
- **Age isn't stored.** It is worked out from the birthdate, for today (or the day of death) and for the
  scene. If a date is only a year, the age is shown as "about 30".
- **Measurements** keep the original text. Bust, cup, waist and hips are read from it where it has the usual
  form, which covered over 99% of those filled in. Cup letters differ between countries, so filtering by
  cup compares the letter as written.
- **Body groups are worked out, never stored or tagged.** Height, breasts, butt and shape come from the height and
  measurements, so they change when those do and can be filtered like any field. The limits are in one place
  ([`body.py`](../../experiments/09-v1-schema/body.py)) and will be a setting:

  | | Groups |
  |---|---|
  | Height | Petite under 158 cm, average, tall from 170 cm |
  | Breasts | Cup and band together, since a 36C is as large as a 34D: small (up to 34A), medium (B, C), large (D, DD), very large |
  | Butt | Hips: small under 34 inches, medium, large from 36, very large from 39 |
  | Shape | Straight when the waist is under 7 inches narrower. Otherwise top-heavy (bust 4 or more over hips), pear (hips 2 or more over bust) or hourglass |

  Cup letters are read as American unless only British sizes have them. BMI is left out: few have a weight.
- **Aliases, links, ids at other services, custom fields and sources** look the same for every kind, so they
  share tables. Triggers clean up, because such rows can't have a normal reference.
- **A removed custom field** keeps its values aside in `custom_removed` until someone deletes them. What a field is
  called and means is in `custom_names`, by its own name, which never changes.
- **Every value has a source.** Automation fills empty fields, and may replace what the same source gave
  earlier, but never what a person entered.
- **Pictures** are files named by their hash, so equal ones are stored once.
- **Vectors of videos** are in files below `visual/`, with one row for each video in `visual_sets`: the database is copied before
  every step, and they can take gigabytes ([how](visual-index.md)).
- **Secrets aren't here.** Keys for StashDB and others are in `secrets.toml`, readable only by the server.
- **Changes to the tables** are numbered steps, run at start-up after an automatic backup.

## Looking for files and working in the background
- **A scan compares, and deletes nothing.** Files that are gone get `missing_since`, and their scenes stay. A file with the same
  fingerprint elsewhere is the same one, moved.
- **A quick scan only opens folders that changed**, by their time on disk. A full one, nightly, also sees files rewritten in place.
- **`jobs` holds what is still to do.** Finished work is removed. Work that was cut off starts again, three times at most.
- **`scans` holds what each one found**, and why one changed nothing.

## New scenes
- **`new_scenes` lists what scans found** until it has its details, or someone says it's fine. `matches` holds what services
  answered, `runs` and `changes` what was filled in and what was there before, so it can be undone.
- **A match is certain** when the file is the same (its oshash, and the length within a second) or the pictures are (phash at most 8
  bits apart, the length within 5 seconds), or when two names, or a studio, a date and a name, are in the file's name and the length
  fits. And only if exactly one scene fits best. The rest waits for a person.
- **Only empty fields are filled.** A cover that was only a moment from the file may go. Tags this library doesn't have are left out.
- **Several services**: the first in order that is certain fills in, then the others that are certain of the same scene fill
  in what is still empty. Who is in it comes from the first; each fills in what is empty about the people it knows too.
- **Linking** a library asks one service about scenes it doesn't know, by fingerprint only, and is one run that can be undone.
  `new_scenes.asked` keeps which services were asked about a new scene, to tell what each of them did.
- **From a scene's page** the services that don't know it are asked, a certain match is filled in at once, and each time is
  a run of its own (`runs.what` is `Scene`), so it doesn't show up among new scenes. A new scene that is done stays done.
- **Tag categories** come from the services that know a tag (`queryTags`, the whole list a hundred at a time: `findTags` is too new for StashDB). `tags.category_id` points to
  `tag_categories`; the first service in order that has one decides. Only for sorting tags on a scene's page. Tags are asked
  about by themselves once (`tags.category_at`), when a key is added, after a look-up and when the server starts.
- **Finding details for many** is a run (`Find details`), made when it starts. `run_scenes` (005) says what became of each
  scene, also those it only found suggestions or nothing for, so its page of results lists them all. A service that knows a scene is asked by its id, 40 to a
  question; the others by their files only. Unclear matches stay open as suggestions on each scene's page.
- **Editing by hand** is a run too (`runs.what` is `Edit`). What a person typed has the source `person {id}`; what they took
  from a match keeps the service as its source. Studios, performers and tags made while editing go again with an undo.
- **People** of a gender in `server_settings.leave_out` aren't put on scenes or filled in, also when they are in the library already. A library with fewer than 5% of a gender among at
  least 50 people starts with that gender left out.
- **Somebody is the same person** if they have the service's id, or the same full name and no other id there. A first name alone, or
  one of someone's other names, waits for a person.
- A library can be kept out: `libraries.lookups`.

## The move from Stash
1. It reads a copy of Stash's database and never writes to Stash.
2. It fills an empty Alcova. Ids stay the same, which keeps the move simple and checkable.
3. Ratings, favourites, history, progress and filters go to the person doing the move. Values that came
   from Stash get the source `stash`: lookups don't replace them, since nobody can tell which were typed.
4. Covers and photos are copied and checked against their hash. Reusing Stash's previews isn't built yet.
5. Tags that a plugin only used to label measurements are left behind. The move lists them first;
   `--leave-tags` says which ones stay.
6. It compares every copied value with Stash, both ways, before the new database gets its name. If anything
   differs there is no new database, only a list of what differs.
7. **A complete copy of Stash's database stays in `archive/`.** Groups, images and galleries have no tables
   yet. When they do, they can be brought over from there, even if Stash is long gone. Pictures used by
   groups are copied already.

Saved filters that the translator rejects are listed in the report and stay in the archive. A translated
filter can still lose options or change results. The [Stash move audit](stash-move-audit.md) records what
survives the move, known omissions and a synthetic reproduction.

The code is `server/src/stash.rs`. One list of fields is used both to copy and to compare, so a mistake in the list
itself would go unnoticed; `server/checks/move.py` has its own rules for that reason. Run it after changing the list.
Links without an address are skipped, and other names that only differ in capitals become one.

## Open
- Images and galleries are left out on purpose until someone designs their pages.
- Merging a Stash library into an Alcova that already has scenes isn't planned for version 1.
