# What the tests showed

The prototype existed to find technical limits before designing version 1. This is what was tested,
what came out, and what it decided. The scripts are in [`experiments/`](../experiments/README.md),
the choices that followed in [`decisions.md`](decisions.md), and the code in [`code.md`](code.md).

**Setting.** Measured in December 2026 on a virtual machine with 8 cores of an i7-1260P, no graphics
card, and the media on a NAS over NFS. The library has about 24,400 scenes, 633,000 tag links and
5,400 folders. Browser tests ran on the same machine, so a network adds a little. Times vary: the
same playback test once took twice as long when the machine was busy. Comparisons with Stash use
v0.32.1 unless noted.

| # | Question | Answer |
|---|---|---|
| 1 | Can scans be nearly free? | Yes: 0.15 s quick, 0.5–0.6 s full |
| 2 | Can a new file be ready in seconds? | Yes: about 3 s, with identical phashes |
| 3 | Does it stay fast at ten times the size? | Yes: filters 4–41 ms with 243,710 scenes |
| 4 | Can 10,000 scenes be edited at once? | Yes: 0.2 s for a tag, 0.9 s for a performer |
| 5 | Can the community scrapers run, safely? | Yes, in a separate locked-down helper |
| 6 | Can people make scrapers by clicking? | Yes, on the few sites tried |
| 7 | Can awkward files play without a graphics card? | Yes, except full-size 4K conversion |
| 8 | Can plugins change the interface without slowing it? | Yes, even when they misbehave |
| 13 | Can plugins run inside the server, without a process each? | Yes, as WebAssembly: 2 µs a call, each failure stays in the plugin |

## 1. Core: scanning, queue, browsing

| | Result |
|---|---|
| Quick scan, nothing changed (folder times only) | 0.15 s |
| Full scan, nothing changed (every file) | 0.5–0.6 s |
| Stash on the same library | 35.9 s |
| Filters, including tag hierarchies and exclusions | 1–50 ms (before the in-memory index) |
| Scrolling | about 60 fps; titles in about 0.15 s after a jump |
| Hover preview | playing after about 0.25 s |

- The scan is fast because 32 threads ask the NAS at once and the database is loaded in one go. The
  same walk with one request at a time took 18.5 s, so waiting on the network could explain about half
  of Stash's time. Stash also does at least three lookups per unchanged file. That part is read from
  its code, not profiled.
- Not measured: a NAS that has to read folder data from disk first.
- Blind spot: a file rewritten with the same size and time isn't noticed.
- Jobs survive `kill -9`, and one greedy plugin can't block scans or other plugins.

## 2. Processing a new file

Twelve library files in six formats were removed from a copy of the database and added again.

| | Stash's commands | First version | Final |
|---|---|---|---|
| A 720p scene | 19.5 s | 10.8 s | **2.7 s** |
| All 12 files | 291 s | 122 s | **38 s** |
| Processor time for the 12 | 1,651 s | 623 s | **278 s** |

Other single files: 3.0 s (720p HEVC), 3.7 s (1080p), 6.5 s (4K).

- **What made it fast:** using libav inside the program instead of starting `ffmpeg` about 120 times
  per scene; asking the decoder for the picture at once instead of reading to the next keyframe; not
  decoding frames nothing depends on; sharing seeks between phash and preview.
- **Phashes were bit-identical** to Stash's on all 12. This needs ffmpeg's exact scaler settings.
- **StashDB:** 11 of 12 matched, all to the same scene as in Stash; the twelfth had two equally good
  matches and was left for review. Asking by file hash first identified 7 within about a second.
- **Previews** score the same as Stash's settings (SSIM 0.983 for both).
- Rotated and very short files take the slower path. Damaged ones fail without harming the server.
- "Stash's commands" is an emulation of what it runs, not Stash itself.

## 3. Ten times the library

| 243,710 scenes | Result |
|---|---|
| Any filter or sort tried, first time | 4–41 ms |
| Filter and sort by title right after an edit | 45–58 ms |
| Edit one scene / 5,000 scenes | 8 ms / 0.1–0.4 s |
| Four people filtering during non-stop edits | median 6 ms, worst 143–192 ms |
| Memory / start-up | about 510 MB / about 1 s longer |

- **The first design failed:** SQL queries plus a cache emptied by every edit were too slow for live
  counts and for filtering after edits. Filters, sorts and counts now come from an in-memory index
  (`src/index.rs`); SQLite remains the truth and edits re-read only the scenes they touched.
- A test compares the index with SQLite through 1,500 random filters with edits in between.
- In Chromium: first load 248 ms on desktop and 348 ms on a simulated phone, filters 108 and 138 ms.
- **Cost:** anything that writes straight to the database isn't noticed. Changes must use the API.

## 4. Bulk edits on 10,000 scenes

| | Stash | Prototype |
|---|---|---|
| List 10,000 scenes | 5.4–5.7 s | about 0.3 s |
| Add a tag, as Stash's UI asks | not done after about 6 min (5 GB cap) | **0.2 s** |
| Add a tag, asking only for ids back | 6.1 s | **0.2 s** |
| Remove a performer, asking only for ids back | 3.3 s | **0.95 s** |

- Stash's UI asks for the full details of every scene it just edited, and Stash updates one by one.
- Performers cost more than tags because their names are in the text index, which SQLite rebuilds per
  scene. If it ever matters, match names in memory and keep them out of the text index; renames would
  then be free too. Accepted as it is.

## 5. Community scrapers

104 scrapers ran in both Stash and an isolated helper (`compat/scraperd`, since removed; see the tag `prototype-and-design`) built around Stash's engine.

| | Same data | Nothing from either | Different |
|---|---|---|---|
| Scene and performer pages (100) | 89 | 11 | 0 |
| Name searches (19) | 11 | 8 | 0 |
| Pages needing a real browser (3) | 2 | 1 | 0 |

- **Are they often broken?** Of 70 scene results, 54 were complete, 6 partial, 3 nearly useless, 4 hit
  dead pages or site problems and 3 were unclear. These were mostly popular sites.
- 534 of the 701 are plain recipes without a script. The official index has 682 packages, with checksums.
- **Safety:** a hostile scraper could first read another scraper's settings and plant files there.
  Landlock closed that. After it, none of the attempts to reach files, the home network or the host worked.
- Some sites refuse any server. That isn't solvable reliably, and led to the browser extension.
- **Licence:** the helper contains Stash's engine and is therefore AGPL-3.0.
- Not tested: scraping from a scene's existing details, sites with a login. About a dozen scrapers call
  Stash's own API and would need an imitation of it.

## 6. Making scrapers by clicking

A browser extension (`extension/`) where you point at the title, date and performers once.

| On saved pages of three sites, learned from one page | Correct |
|---|---|
| Title | 154 of 154 |
| Date | 154 of 154 |
| Performers, where the example page listed them (two sites) | 112 of 112 |

- On the third site some pages list no performers, and one listed someone else **without a warning**.
- **Recorded clicks** (made-up site only): search, choose, open, read worked for 11 of 11 performers,
  and for 11 of 11 after a redesign, with the changed field flagged.
- It holds up because every field keeps several ways to be found, which vote: label, place, link kind.
- It stops when a site asks for a human check, and asks for access one site at a time.
- Works in Firefox on desktop, and on an Android phone with Firefox Nightly ("quite user friendly").
  The Chrome test hasn't been rerun since the Firefox changes.
- Not tested: recorded clicks on real sites; description, tags and image fields.

## 7. Playback

| What 24,435 files need, on a device that plays HEVC | Share |
|---|---|
| Nothing | 98.6% |
| A new container, or only the sound converted | 0.8% |
| Full conversion (WMV, VP6, MPEG-4) | 0.5% |

Without HEVC, about 23% need full conversion.

| Until the first video is ready | Stash's settings | Ours |
|---|---|---|
| Container or sound only | 0.5–3.3 s | **about 0.02 s** |
| WMV 720p | 1.0–1.4 s | **0.2–0.3 s** |
| HEVC 1080p, converted | 1.8–3.1 s | **0.2–0.8 s** |

- **How:** libav in helper processes that are already waiting, a small first piece, and no conversion
  of what the device can play. Reading stops when the viewer is 30 s ahead, which stops the work too.
- In Firefox, 26 files played, jumped, ended and jumped back; most jumps took 0.1–1 s, the worst 3.7 s.
  Of 1,002 starts over all 334 rare files, one failed, 8 s before the end of an MPG.
- **Limits:** four 720p WMV streams at twice normal speed or better; about three 1080p HEVC; 4K only
  when shrunk to 1080p (two at once, lower quality), since full size reached 0.2× speed.
- One low-priority background job leaves a heavy 1080p file at 2.3×. Eight normal ones push it to 0.5×.
- **Firefox bug:** reads fail after jumps in large files, also from a plain web server. The player
  switches to repackaging in the same spot.
- Lessons: sound must begin exactly where the picture does or browsers wait forever; some files have
  timestamps that run backwards or are missing; changes to a browser's buffer must be queued.
- Used on a real phone over Wi-Fi ("very smooth"). Not tested: iPhone, Chrome, hardware conversion.

## 8. Plugins in the interface

| | Result |
|---|---|
| Grid pages with no plugins, good ones, and eleven kinds of misbehaviour | about 4 ms; worst 17 ms |
| Badges for 60 scenes | about 10 ms after the page |
| Scrolling with a crashing or flooding plugin | 60 fps, desktop and simulated phone |

- The misbehaviour: slow, hanging, crashing, crashing at start, nonsense, flooding, an endless line,
  wrong badges, eating memory, a busy loop, changing other scenes. No other plugin or page was affected.
- **What makes it work:** nothing waits for a plugin. Badges arrive through the event stream, answers
  have time limits, and a replaced part falls back to the built-in one.
- Plugins describe badges, forms and settings as data, and the same description worked on phone and
  desktop. A TV client is the remaining proof.
- A hanging cover plugin costs the first covers 15 s; after that it is skipped for a minute.
- **No sandbox yet.** Mistakes are contained, bad intentions aren't. Test 5 shows a way.
- Not tested: scheduled plugin jobs, plugins adding pages or filters, a real TV app.

## 11. File names
Asked the library about itself: 23,311 file names as questions, its own scenes as the answers
([script](../experiments/11-file-names/names.py)). Nothing was sent anywhere.

| Found in the name, and the length agrees | Right | Wrong | Several |
|---|---|---|---|
| studio + date + performer or title | 4,507 | 1 | 0 |
| studio + performer + title | 3,294 | 4 | 5 |
| performer + title | 7,771 | 13 | 71 |

- Without comparing lengths, performer + title was wrong 224 times.
- Newly added files are named better: the first rule found 615 of the last 949, all right.
- **Not shown by this:** a service knows many more scenes than one library, so more may look alike, and its lengths may
  differ from the file's, so fewer will be certain. Check it on real lookups before trusting the numbers.

## 12. Speed of version 1
[The script](../scripts/speed.py), on a copy of the real database: 24,371 scenes, 5,361 folders on a NAS (NFS), 8 threads. Requests
are timed by a program on the same computer, 200 of each with random tags, words and places in the list.

| | Median | 95% | Worst |
|---|---|---|---|
| A page of 60 scenes, anywhere in the list | 2.8 ms | 5.6 | 8.2 |
| With one tag and the tags below it | 3.0 ms | 4.1 | 5.2 |
| With four conditions | 3.7 ms | 4.5 | 5.5 |
| With a performer | 1.9 ms | 3.4 | 4.3 |
| Searching for a word | 2.3 ms | 3.6 | 4.7 |
| Searching for the start of a word | 3.5 ms | 5.3 | 14.9 |
| Counts beside the filters | 3.3 ms | 5.5 | 7.9 |
| Everything about one scene | 3.4 ms | 6.0 | 6.8 |
| Start, until it answers (5 times) | 179 ms | | 199 |
| Quick scan, nothing new (5 times) | 134 ms | | 145 |
| Full scan of 25,157 files, nothing new (5 times) | 584 ms | | 607 |
| Cover, preview and timeline of one scene (20, median 28 minutes and 370 MB) | 2.1 s | | 6.8 s |

- **Scans need a pause between them to be measured.** Right after another, a full scan took 0.2 to 0.3 s, because the computer
  remembers files on a NAS for up to a minute. With 90 s in between it took 0.58 s.
- Not measured: a NAS that has to read its folders from disk first, and reading a new file before its pictures are made.
- Of 9 videos in H.264, HEVC and WMV3 all got exactly the fingerprint (phash) Stash had given them, so lookups by it keep working.

## 13. Plugins inside the server
[The trial](../experiments/12-wasm-plugins/README.md): wasmtime 51 with the component model, plugins built with Rust 1.100
for `wasm32-wasip2`, on the same computer as section 12. The quick-rate example plugin, written again in Rust, and one
that misbehaves on purpose.

| | |
|---|---|
| Size of a plugin | 100–120 KB, one file for every system |
| Compiling a plugin | 40–70 ms, once; loading it compiled again 0.3–0.4 ms |
| A new instance and one call, which keeps every call apart | 25 µs |
| One call to a kept instance, with a form back | 1.7 µs |
| Added to the program: wasmtime, its compiler and WASI | 18 MB stripped (Alcova itself: 29 MB) |

Each kind of misbehaviour stopped only that call, and quick-rate answered right after it every time:

| The plugin… | What happened |
|---|---|
| Panics | Stopped at once (a trap), 0.7 ms |
| Loops forever | Stopped when its second ran out, 1.0 s: one clock for all plugins, a number of ticks per call |
| Asks for ever more memory | Refused past 64 MB, stopped after 19 ms |
| Fetches from a site its manifest doesn't name | Told no by the server; nothing is sent |
| Asks for another scene than the one it was given | Gets nothing, as if it didn't exist |

Rust's own library expects a few WASI basics, so the host provides them, with no files, network, environment
or arguments granted. Not tried: plugins in other languages (Go, JavaScript and Python can all build components,
with larger files), calls that wait on the network inside a plugin, and running without the compiler (wasmtime's
interpreter, smaller and slower).


## 15. Studio navigation experiment

Serve `server/web` locally with Vite and open `studio-options.html`. The preview uses the app's styles and scene-card layout with a fictional parent, two subsidiaries, twelve scenes, and four performers. Start on East Star’s filtered grid. Switch between **Direct filter** and **Studio hierarchy** without changing studios. Follow the links to its parent North Star and sibling West Star. Try **Search studios** with Star. Browse a scene's performer and use Back. Switch options to repeat. The studio page, descriptions and related counts are mock data; no library or external service is contacted.

From the search results, direct filtering takes one click to East Star's scene list. Choosing North Star in the hierarchy takes two clicks to East Star, where its scenes are already visible; **See all scenes** adds a third click to the filtered list. Search can also open East Star directly in either option. The mock's Back retraces its pages, but does not restore the search dialog. The hierarchy makes the parent and sibling discoverable while the filter reaches scenes sooner. Counts here include visible descendants; they are illustrative, not permission-tested.

In the app, `Find.svelte` sends the studio hit's ID and name to `app.only`; scene cards and scene details do the same. `only` replaces the scene filter and navigates to Scenes. Studio filters include descendants. Search closes its history entry before navigating, so Back returns to the preceding page, not the original search. The filtered list exposes performers on its scene cards, but does not offer a studio hierarchy or a dedicated list of related performers. The mock's performer page is illustrative: the current scene-card performer button filters scenes instead.

Recommendation: keep filtered navigation. A permanent studio route needs a demonstrated need to browse parent and subsidiary relationships or studio details; parent IDs exist in the index, but a viewer-safe hierarchy and its counts are not provided by this mock. Decide whether counts include descendants, how invisible or empty studios appear, and whether Back should restore search before implementing such a route. This is a static comparison, not a usability study or production integration.
