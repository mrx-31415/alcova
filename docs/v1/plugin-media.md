# Pictures and clips made by plugins

**Proposed, for review** ([X10](https://github.com/mrx-31415/alcova/issues/99)). Nothing here is built yet. It builds on
the badge contract ([findings 14](../findings.md#14-a-badge-plugin-with-least-privilege)) and on the worker protocol
([X5](https://github.com/mrx-31415/alcova/issues/41)). Read the [plugin decisions](../decisions.md#plugins) first.

A plugin makes something to look at for an item. Alcova checks it, keeps it, serves it under the item's own access
rules and shows it where the photo is. The plugin decides how it is made, and what it remembers to decide that.
Alcova never runs what a plugin returns: it only stores and plays it.

## What a plugin may add

| Kind | Item | Shown | Who makes it |
|---|---|---|---|
| `portrait-clip` | Performer | Where the photo is: cards and the performer page | A worker plugin ([X11](https://github.com/mrx-31415/alcova/issues/100) is the first) |
| `better-picture` | Performer or scene | It becomes the photo or cover. The original is kept | A worker plugin, see [below](#sharper-pictures) |

Those are the kinds for now. A later kind gets its own row with its own
limits, and a plugin can only add kinds its manifest names.

## Format and limits

A clip is one file. H.264 in MP4 is the one to make: it plays on every phone, browser and TV, mostly in hardware.
The other codecs are accepted for plugins that want smaller files, but a device that can't play one shows the photo.

| | `portrait-clip` |
|---|---|
| Container | MP4 (WebM for VP9 and AV1) |
| Video | H.264 (recommended), HEVC, VP9 or AV1. 8 or 10 bits, 4:2:0 |
| Other streams | None: no sound, subtitles or data |
| Size in pixels | Longest side 256–800, both sides even, the photo's shape within 2% |
| Length | 2–20 seconds |
| Frames per second | 10–30 |
| File | At most 1.5 MB. Aim for under 700 KB: a page of performers loads many at once |
| Loop | The plugin makes the end meet the start. Alcova doesn't check the seam |

Its shape matches the photo's, so the switch from photo to clip doesn't jump.

**Small enough to load fast.** A slow loop of 16 seconds at 600×800 and 25 frames a second was 2 MB with x264's CRF 20,
1.1 MB with 24 and 0.65 MB with 27, which looked the same on a card and on the performer page. So use CRF 27, a slow
preset and a single keyframe (`-preset slower -crf 27 -bf 5 -g 9999`). At most four clips load at a time, and one
starts before all of it has arrived.

**Checking.** Checks run in the media helper process, like everything that opens a file with ffmpeg, so a bad file
ends only the helper. The file size comes first, before the file is opened. Then the streams, codec, size, length and
frame rate are read and every frame is decoded once. A 4-second 512-pixel H.264 clip of 100 frames took 0.08–0.09 s
on one core, including the start of ffmpeg. Then the file is copied into a new file without re-encoding, which drops
metadata and, for MP4, puts the index first for quick starts. What is kept is that copy.

The codec string a browser needs (such as `avc1.64001e`) is read from the file, never taken from the plugin. A file
that fails a check is deleted, and the log says why and which plugin made it.

## Sharper pictures

A plugin with `adds = ["better-picture"]` and `reads = ["picture"]` makes a small photo or cover larger. Its job is

```json
{"type":"start","job":"job-8","input":{"kind":"better-picture","picture":"/abs/photo","picture_hash":"9e10…","out":"/abs/out/job-8/"},"settings":{}}
```

It answers with `{"media": {"file": "picture.webp"}}`, or `{"media": null}` when it has nothing better.

- WebP, JPEG or PNG, at most 20 MB, at least as large as the original on both sides, and of the same shape within 2%.
- By itself Alcova asks for new covers or photos only, if an administrator chose that: small ones or all, of those that came or changed since. All that came in within twelve hours is one change.
- Otherwise it asks only when someone does: one photo or cover, some that were selected, or all whose longest side is below 700 pixels. Those asked for by hand can be any size: a large one keeps its size and only becomes sharper.
- What it makes is used right away, unless someone chose another picture meanwhile. That is an ordinary change: it shows under Changes and can be undone, all that was asked for at once together.
- The original stays. Someone who may edit can compare the two, and go back and forth between them at any time.
- One that was made isn't made again with the others, unless the plugin's version or settings changed and someone asks for it. It is always made from the original, and what is in use stays until the new one is there.

## How a plugin hands it over

It hands the clip over through a worker job, with protocol 1 from X5 plus a few input and result fields:

```json
{"type":"start","job":"job-7","input":{"kind":"portrait-clip","photo":"/abs/photo.jpg","photo_hash":"9e10…","out":"/abs/out/job-7/"},"settings":{"strength":0.6}}
{"type":"result","job":"job-7","media":{"file":"clip.mp4"}}
```

- `photo` is the performer's photo, readable and nothing else. `photo_hash` is its hash, for the plugin's own cache.
  The photo is the only part of the library the job gets: no name, no scenes and no other performers.
- `out` is an empty folder for this job. `file` is a name in it, never a path. Anything else in the folder is deleted
  after the job.
- `"media": null` means "nothing for this one", such as no face found. The plain photo stays.

The time and output limits of X5 apply. A late result after a cancel is ignored, as are proposals.

**Reading ahead.** A plugin whose manifest says `ahead = true` may hear of the next job while it works on one:

```json
{"type":"soon","job":"job-8","input":{…},"settings":{…}}
```

- It is what `start` will say, without `out`. The plugin may read the files meanwhile. It answers nothing and changes nothing
  outside its memory, and the job it works on goes first.
- Then comes `start` for `job-8`. Compare its input and settings: when they differ, another job took its place, and what was read
  is of no use. A newer `soon` replaces an older one, and it may be that neither comes.
- It isn't sent each time. Only a worker machine that took the next job early does, for a plugin's own jobs in a row.
- An error while reading ahead waits for `start`.

**Showing its work.** A progress line may say what the job is doing, and show a picture of it:

```json
{"type":"progress","job":"job-7","done":0.4,"note":"Painting out the background","picture":"step.jpg"}
```

- `note` is one line, cut at 120 characters, with control characters taken out. It stays until the next note.
- `picture` is a file the plugin wrote in `out`, never a path. JPEG, PNG or WebP of at most 8 MB. The server
  makes it at most 320 pixels wide, keeps only the latest one in memory, and forgets it when the job ends. At
  most one picture is taken every 0.3 seconds; one that can't be used is left out and logged, and the job goes on.
- Both show beside the job under Settings, Background work, to administrators only (`GET /jobs/{id}/glimpse`),
  since a picture usually shows a performer.

## A plugin's own store

Each plugin has a folder of its own that it keeps between jobs: `data/plugins/<id>/store/`. Only that plugin reads and
writes it, and it is passed to the worker at start. It holds the plugin's cache and anything else it works out, such
as models it has downloaded once it was allowed to, or "no face in the photo with hash 9e10…". The plugin's settings
stay with Alcova, which shows them as forms and passes them with each job, so they are backed up and shown like
other settings.

**Whether something is worth trying again is the plugin's to decide, from its store.** Alcova doesn't remember that
a plugin made nothing. It asks again whenever a pass runs, and a plugin that cached its answer under the photo's
hash answers in microseconds. A new photo has a new hash, so the plugin looks at it again by itself.

A store's size is shown under Settings, Plugins with the plugin's media. Removing the plugin removes its store.
Of a plugin that [answers requests](plugin-api.md), a copy stays.
Backups include it unless the plugin marks it as cache, which can be thrown away.

## Workers on other computers

Heavy work, such as the soft smile of [experiment 14](../../experiments/14-moving-portraits/README.md), can run on a
worker machine, such as one with a graphics card that is only on now and then. The plugin is the same folder there,
run by `alcova worker`, this same program, with the supervisor Alcova uses for its own plugins. It knows no kinds of job: a job names its files, and what comes back is the plugin's own
files and result line, which the job's kind checks here. [Findings 18](../findings.md#18-plugin-work-on-another-computer)
tried it, and [workers](workers.md) is where it goes next.

**Worker machines** are added under Settings, Background work, with **Add worker machine**, and each plugin picks the
ones its jobs may go to. Adding one shows a line to run in a terminal on that machine, which works once and for ten
minutes: `curl -fsSL http://alcova.example:8600/api/v1/work/join/K7Q4MX2P | sh`. It fetches this server's own program
and [uv](https://docs.astral.sh/uv/) into one folder of the user's (`~/.local/share/alcova-worker`), trades the code for
the machine's key, which stays on the machine, and installs a user service that starts with the machine. Nothing needs
root. Then the machine says how it is (its system, processor, graphics card and what it does, under Background work),
fetches the packages of the plugins that picked it, sets each up and takes their jobs. When Alcova changes, the
machine fetches the new program and starts again. **Set up again** makes a new line; the old key works until it runs.
Linux only so far; a machine of another system or processor than the server's is told so. **Where it runs** is chosen per plugin under Settings, Plugins: here (the default), elsewhere
(only on the machines it picked;
jobs wait while none is on), or either (on a worker while one has asked for work in the last two minutes, here
otherwise). The same job runs either way, so the local plugin is the slower fallback by itself.

**A machine's key** is good for the jobs of the plugins that picked it and
nothing else: it is not an API key and opens no other request. A plugin that no longer picks a machine, or removing
the machine, takes back the job it holds.

| Request (`Authorization: Worker <key>`) | |
|---|---|
| `GET /work/join/{code}` | The setup script, pointing back at the address it was fetched from. With `?on=windows`, one for PowerShell. No key: the code is the proof, used once |
| `GET /work/program` | Alcova's program of this version for the machine's system (`os`, `arch`), with the code (`?code=`) or a key. Ranges are answered |
| `POST /work/join` | `{"code": "…", "system": {…}}`: the machine's key, in exchange for the code |
| `POST /work/hello` | `{"system": {…}, "state": "Ready"}`. The answer lists the plugins that picked it and are on, each with its version, package hash, runtime and setup, and the hash of the program for its system, or nothing while that isn't known |
| `GET /work/plugins/{id}` | A plugin's package, as a zip: its folder without `venv`, `models`, `work`, `store`, `media`, `cache`, hidden files and links |
| `POST /work/claim` | `{"plugins": ["moving-portraits"]}`, the plugins this machine has. The next job of those that picked it, or 204: a lease token, the plugin, the kind, the plugin's input and settings, the most its files may take, and the files it reads by name, each with its link, hash and size. `"holding": ["…"]` names the lease it still works on, and gets it the next job, to fetch the files of meanwhile: two at most. Asking again gives up what it doesn't name |
| `GET /work/{lease}/files/{name}` | A file the job names, and nothing else of the library. Ranges are answered, so a large one comes in parts |
| `POST /work/{lease}/progress` | `{"done": 0.4, "note": "…"}`. Renews the lease and shows under Background work. The answer says `cancel` when the plugin was turned off or set to run here |
| `PUT /work/{lease}/files/{name}` | A file the plugin made. More than the kind allows in all (1.5 MB for a clip) ends the job |
| `POST /work/{lease}/result` | The plugin's result line without `type` and `job`, such as `{"media": {"file": "clip.mp4"}}` or `{"media": null}`. The kind checks it as it checks a result made here; the job ends either way |
| `POST /work/{lease}/error` | `{"message": "…"}`: the plugin failed. With `"couldnt_start": true` its program couldn't start, so the job waits again: see [When a plugin can't start](workers.md#when-a-plugin-cant-start) |

- **A lease holds 60 seconds** and every progress line renews it. A worker that is shut down, sleeps or loses the
  network loses the job: it waits again, and fails after three tries. Whatever the worker sends about it later is
  answered 410 and dropped: a late result, a second one, or one after the job went to another worker.
- What a worker sends is checked like a plugin's own output: progress that goes back, a clip that is too large, not a
  clip, or breaks the format rules ends the job with the reason, under Background work, Failed.
- **Setting a plugin up** on a machine: its package is unpacked over what it had, so its environment, models and store
  stay. A manifest's `runtime = "python-3.12"` makes uv set up that Python in the plugin's `venv` (with pip), and
  `setup = "setup.sh"` is run next, with the `venv` first on the path, to install packages and fetch models. Whatever
  fails shows as *Needs attention* with the last line it printed, and is tried again when the plugin changes or after
  ten minutes.
- **On each system.** `command` and `setup` name a file. A Python one (`worker.py`) is started by Alcova with the plugin's
  own Python, or the computer's where it has none, and works everywhere. Scripts of the shell only start on Linux and Mac:
  on Windows, `command = "run"` is `run.exe`, `run.py` or `run.cmd` in the same folder, and `setup = "setup.sh"` is `setup.exe`,
  `setup.py` or `setup.cmd`. So one package can serve all systems. The environment's programs are in `venv/Scripts` on
  Windows. A plugin starts without a `PATH` there too, and everything it started ends with it.
- **What stays local:** progress pictures, the plugin's store (each worker keeps its own) and nothing of the library
  but the files of the job it holds. A worker keeps fetched files by hash, so a photo or video comes once.

## Permissions

`/#/settings/plugins/<id>` opens the settings at one plugin, so a guide or another page can link to where it is turned on.

A plugin asks for what it needs in its manifest, and the administrator sees the list when installing it. The badge
manifest's `reads` ([findings 14](../findings.md#14-a-badge-plugin-with-least-privilege)) is the first part of this.
For this kind of plugin the list grows:

| Permission | Example in the manifest | Says |
|---|---|---|
| Read | `reads = ["performer.photo"]`, `["picture"]`, `["scene.video"]`, `["person.library"]` | What the job's input may hold |
| Add | `adds = ["portrait-clip"]`, `["better-picture"]`, `["moments"]` ([plugin moments](plugin-moments.md)), `["recommendations"]` ([lists](plugin-recommendations.md)) | Which kinds it may add |
| Store | `store = "50 GB"` | That it keeps a store, and its most |
| Sites | `sites = ["models.example.org"]` | Which sites it may reach, and only those. None by default |
| Graphics card | `gpu = true` | That it may use one when there is one |

Settings are a `[settings]` table of defaults. A `[help]` table may give each one a short line, shown under it on the
plugin's page: `strength = "0 is still, 2 moves the most"`. Help for a setting that doesn't exist, or longer than
120 characters, makes the manifest invalid. A `[choices]` table gives a setting that is one of a few its values, shown
as a list to pick from: `model = ["Fast", "Accurate"]`. They are 2 to 20 different texts, and the default is one of them.

- **Installing** shows the list in plain words. Turning a plugin on gives all of it, or it stays off. A plugin is
  installed from a [source](plugin-sources.md), or by putting its folder in `data/plugins/<id>/`; either way it shows
  under Settings, Plugins, off. Optional permissions, such as a graphics card that only makes it faster, can come later.
- **Upgrading** to a version that asks for something new needs the administrator's yes. From a source that is asked
  before anything changes. Where someone replaced the folder by hand, the plugin is off, and what it made isn't shown,
  until the administrator agrees. A version that asks for less goes ahead by itself.
- **Taking permissions back** is turning the plugin off.
- **Enforcement.** For WebAssembly plugins the server enforces every permission itself, as the badge trial shows. For
  worker plugins today it is the server's word against the program's: the input, the store folder and what is kept
  are the server's to give, but sites, other files and the graphics card need the operating system's confinement
  ([findings 15](../findings.md#15-plugin-work-in-a-supervised-process)). Until that is in place, installing a worker
  plugin says so, and sites are a promise, not a wall.

This covers the plugins of this document. Where plugins come from and how they are updated is in [sources](plugin-sources.md).

## Which performers

The administrator chooses, per plugin, which performers get clips and in which order they are made. The selection is
a filter and a sort, the same as on the Performers page, with an optional limit such as "the first 500". It is kept
with the plugin's settings as the query itself, not as a link to a saved filter, so editing or removing a saved
filter changes nothing here. `my.` fields, such as favourites, mean the administrator who chose it.

A pass runs when the plugin is turned on, its settings or selection change, or a photo is uploaded, and every five
minutes for what changed otherwise, such as a new version or a photo from a database. It goes through the selection
in its order and asks for every performer without a current clip. A performer who leaves the
selection keeps their clip until a cleanup.

## Storage and staleness

```sql
CREATE TABLE plugin_media(
  item_kind TEXT NOT NULL, item_id INTEGER NOT NULL, plugin TEXT NOT NULL, kind TEXT NOT NULL,
  photo TEXT NOT NULL, base TEXT NOT NULL, -- the photo's hash, and the plugin's fingerprint, when it was made
  hash TEXT NOT NULL, type TEXT NOT NULL,  -- md5 of the kept file; its full media type, codec included
  bytes INTEGER NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, duration_ms INTEGER NOT NULL,
  made_at INTEGER NOT NULL,
  PRIMARY KEY(item_kind, item_id, plugin, kind));
```

Files live in `data/plugins/<id>/media/<hash[..2]>/<hash>.<mp4|webm>`, beside the plugin's store, so removing a plugin
removes one folder. They sit with the data, not in `cache/`, because remaking them takes minutes, not milliseconds.

**The fingerprint**, `base` in the `plugins` table, is a hash of the plugin's ID and version, its settings in
canonical JSON and the contract version. A clip is current only when its `photo` is the performer's photo now and its
`base` the plugin's, so being stale is a comparison and never a guess:

- A new photo, changed settings or a new plugin version gives another fingerprint. The card shows the photo at once,
  and the next pass asks again.
- A stale clip is never served, not even while the new one is being made: the photo is the fallback.
- Jobs share the plugin's job lane, at low priority, one at a time per worker. With X12 a remote worker can take them.

## Serving

`PersonCard` and the performer page get `clip`, either null or:

```json
"clip": {"src": "/performers/12/clip/9e10…", "type": "video/mp4; codecs=\"avc1.64001e\""}
```

It is null when there is no clip, it is stale, the plugin is off, or the person can't see the performer.

`GET /performers/{id}/clip/{hash}` sends it. The visibility check is the photo's: the performer must be one
the person can see. Otherwise the answer is 404, as for anything they can't see. A hash that isn't the current
clip's is a 404 too, so an old link never brings back a stale clip. The answer never changes for a
given hash, so it is cached for good, as pictures are.

The request goes in `CALLS` in `server/src/tests.rs`, so the stranger and other-library checks cover it.

## Turning off and removing

- **Off.** `clip` is null from the next request, because the query only joins plugins that are on. Files, rows and
  the store stay, so turning the plugin back on shows them again without remaking anything.
- **Removed.** A cleanup job deletes the plugin's rows and its folder, store included. Settings, Plugins shows the
  space each plugin's media and store take, with a button to free the media.

## In the web app

The device setting **Moving portraits** has three choices: always, on hover or focus, never. Its starting value
comes from the system, as with moment clips: never for people who ask for less motion or less data. On touch
screens, "on hover or focus" means the performer page only.

- **A codec it can't play.** The client asks the browser first (`canPlayType` with `type`). If the answer is no, the
  photo stays and nothing is loaded.
- **Playing.** The clip plays muted, looped and inline (`muted loop playsinline`), loads only in view, and at most
  four clips load at a time, shared with moment clips.
- **The photo stays until the clip plays.** It shows until the first frame is drawn, and again if loading or playing
  fails. Nothing blinks.
- **Remote (TV).** Focus counts as hover.
- **Only while a plugin makes them.** The setting shows only while a plugin that adds `portrait-clip` is on, tinted
  in the accent colour, with the plugin's name as a badge that links to its page for administrators. `GET /me` says which plugins are on
  (`made_by`), and nothing more about them.

## Tests

- **Fake plugins:** a fake worker returns a valid clip, a file that is too big, a wrong format (with sound, too long,
  wrong shape, a codec outside the list) and nothing at all. Only the valid clip is kept.
- **Permissions:** a grant covers what was asked and nothing more. Blocking sites waits for the confinement above.
  An upgrade that asks for a new permission waits, off, and shows nothing until it is allowed. One that asks for less
  goes ahead.
- **Store:** a fake plugin caches "nothing" under the photo's hash. A second pass gets a quick answer from the store,
  and a new photo is looked at again. A job is given its own plugin's store and nothing else of the library.
- **Selection:** a filter, a sort and a limit pick and order the jobs. Favourites mean the administrator's.
- **Access:** two accounts with different libraries. Each new request is walked as the other person, through `CALLS`.
- **Staleness:** a new photo, changed settings and a new version each give null at once and lead to one new job.
  The stale file is never sent.
- **Off and removed:** off hides the clip at once and on brings it back. Removing frees the folder.
- **Web:** fallback when the clip is missing, still loading, broken or in a codec the browser can't play, and with
  reduced motion. The phone, TV and desktop clients in `e2e/app.spec.ts` run with a made-up clip.

## Decided in review

1. **Codecs:** one file per clip. H.264 is recommended, and the other three are accepted.
2. **Limits:** a starting point, to be set from X11's measurements.
3. **Setting:** a new device setting with three choices.
4. **Which performers:** a filter and a sort, chosen per plugin.
5. **Trying again:** the plugin decides, from a store of its own keyed as it likes, such as by the photo's hash.
   A new photo means a new look.
6. **Downloads and other powers:** only with a permission given at installation, and asked again when an upgrade
   wants more.
