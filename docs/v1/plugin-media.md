# Pictures and clips made by plugins

**Proposed, for review** ([X10](https://github.com/mrx-31415/alcova/issues/99)). Nothing here is built yet. It builds on
the badge contract ([findings 14](../findings.md#14-a-badge-plugin-with-least-privilege)) and on the worker protocol
([X5](https://github.com/mrx-31415/alcova/issues/41)). Read the [plugin decisions](../decisions.md#plugins) first.

A plugin makes something to look at for an item. Alcova checks it, keeps it, serves it under the item's own access
rules and shows it where the photo is. The plugin decides how it is made. Alcova never runs what a plugin returns:
it only stores and plays it.

## What a plugin may add

| Kind | Item | Shown | Who makes it |
|---|---|---|---|
| `portrait-clip` | Performer | Where the photo is: cards and the performer page | A worker plugin ([X11](https://github.com/mrx-31415/alcova/issues/100) is the first) |

That is the only kind for now. Scene covers stay in the cover slot. A later kind gets its own row with its own
limits, and a plugin can only add kinds its manifest names.

## Format and limits

| | `portrait-clip` |
|---|---|
| Container | MP4 |
| Video | H.264, 8-bit 4:2:0, at most level 4.0 (it plays on every phone, browser and TV, mostly in hardware) |
| Other streams | None: no sound, subtitles or data |
| Size in pixels | Longest side 256–512, both sides even, the photo's shape within 2% |
| Length | 2–6 seconds |
| Frames per second | 10–30 |
| File | At most 400 KB |
| Loop | The plugin makes the end meet the start. Alcova doesn't check the seam |

Its shape matches the photo's, so the switch from photo to clip doesn't jump.

**Checking.** Checks run in the media helper process, like everything that opens a file with ffmpeg, so a bad file
ends only the helper. The file size comes first, before the file is opened. Then the streams, codec, size, length and
frame rate are read and every frame is decoded once. A 4-second 512-pixel clip of 100 frames took 0.08–0.09 s on one
core, including the start of ffmpeg. Then the file is copied into a new MP4 without re-encoding, which drops metadata and puts the
index first for quick starts. What is kept is that copy. A file that fails a check is deleted, and the log says why
and which plugin made it.

## How a plugin hands it over

It hands the clip over through a worker job, with protocol 1 from X5 plus one input and one result field:

```json
{"type":"start","job":"job-7","input":{"kind":"portrait-clip","photo":"/abs/photo.jpg","out":"/abs/worker/job-7/"},"settings":{"strength":0.6}}
{"type":"result","job":"job-7","media":{"file":"clip.mp4"}}
```

- `photo` is the performer's photo, readable and nothing else. It is the only part of the library the job gets: no
  name, no scenes and no other performers.
- `out` is an empty folder of the worker's own. `file` is a name in it, never a path. Anything else in the folder is
  ignored and deleted after the job.
- A result without `media`, or `"media": null`, means "nothing for this one", such as no face found. The plain photo
  stays, and this outcome is kept as well, so the job isn't repeated until the fingerprint changes.

The time and output limits of X5 apply. A late result after a cancel is ignored, as are proposals.

## Storage and staleness

Each item, plugin and kind has one row:

```sql
CREATE TABLE plugin_media(
  item_kind TEXT NOT NULL, item_id INTEGER NOT NULL, plugin TEXT NOT NULL, kind TEXT NOT NULL,
  source TEXT NOT NULL,  -- fingerprint of what it was made from
  hash TEXT,             -- md5 of the kept file; NULL when the plugin made nothing for this item
  bytes INTEGER, width INTEGER, height INTEGER, duration_ms INTEGER, made_at INTEGER NOT NULL,
  PRIMARY KEY(item_kind, item_id, plugin, kind));
```

Files live in `data/plugin-media/<plugin>/<hash[..2]>/<hash>.mp4`, one folder per plugin, so removing a plugin
removes one folder. They sit with the data, not in `cache/`, because remaking them takes minutes, not
milliseconds.

**The fingerprint** is a hash of the photo's hash, the plugin's ID and version, its settings in canonical JSON and
the contract version. A clip is current only when its `source` equals the fingerprint computed now. So staleness is
a comparison, never a guess:

- A new photo, changed settings or a new plugin version gives another fingerprint. The card shows the photo at once,
  and a job is queued.
- A stale clip is never served, not even while the new one is being made: the photo is the fallback.
- The job lane is shared with the plugin's other jobs, at low priority, one at a time per worker. With the X12 work,
  a remote worker can take these jobs.

The administrator chooses which performers get clips: all with a photo, or favourites only. Favourites of anyone
count, but making a clip shows nobody else who chose them.

## Serving

`PersonCard` and the performer page get `clip: string | null`, the hash of a current clip. It is null when there is
none, it is stale, the plugin is off, or the person can't see the performer.

`GET /performers/{id}/clip?v={hash}` sends it. The visibility check is the photo's: the performer must be one the
person can see. Otherwise the answer is 404, as for anything they can't see. A `v` that isn't the current clip's
hash is a 404 too, so an old link never brings back a stale clip. The answer never changes for a given `v`, so it is
cached for good, as pictures are.

The request goes in `CALLS` in `server/src/tests.rs`, so the stranger and other-library checks cover it.

## Turning off and removing

- **Off.** The `clip` field is null from the next request, because the query only joins plugins that are on. Files
  and rows stay, so turning the plugin back on shows them again without remaking anything.
- **Removed.** A cleanup job deletes the plugin's rows and its folder. Settings, Plugins shows the space each
  plugin's media takes, with a button to free it.

## In the web app

The device setting **Moving portraits** has three choices: always, on hover or focus, never. Its starting value
comes from the system, as with moment clips: never for people who ask for less motion or less data. On touch
screens, "on hover or focus" means the performer page only.

- **Playing.** The clip plays muted, looped and inline (`muted loop playsinline`), loads only in view, and at most
  four clips load at a time, shared with moment clips.
- **The photo stays until the clip plays.** It shows until the first frame is drawn, and again if loading or playing
  fails. Nothing blinks.
- **Remote (TV).** Focus counts as hover.

## Tests

- **Fake plugins:** a fake worker returns a valid clip, a file that is too big, a wrong format (VP9, with sound, too
  long, wrong shape) and nothing at all. Only the valid clip is kept.
- **Access:** two accounts with different libraries. Each new request is walked as the other person, through `CALLS`.
- **Staleness:** a new photo, changed settings and a new version each give null at once and queue one job. The stale
  file is never sent.
- **Off and removed:** off hides the clip at once and on brings it back. Removing frees the folder.
- **Web:** fallback when the clip is missing, still loading or broken, and with reduced motion. The phone, TV and
  desktop clients in `e2e/app.spec.ts` run with a made-up clip.

## For the reviewer to decide

1. H.264 only, or also AV1 for smaller files? AV1 doesn't play in hardware on many TVs and older phones.
2. The limits: 512 pixels, 2–6 s, 400 KB. X11 aims for 200 KB at 512 pixels for 4 s.
3. A new three-way device setting, or the existing on/off for moment clips?
4. Which performers: all with a photo, favourites only, or both as a choice (proposed)?
5. Keeping "nothing for this one" outcomes, so a performer without a face isn't tried again on every pass (proposed).
