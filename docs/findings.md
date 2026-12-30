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
| 14 | Can a badge plugin see only what it was granted, and fail safely? | Yes: 29 µs a badge, refused cases never reach it |
| 15 | Can heavy plugin work run in a watched process without trusting it? | Yes: 1 ms to start, 50 µs a job; the operating system must still confine it |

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

### In a browser, on the made-up library
For [P1](https://github.com/mrx-31415/alcova/issues/24): how long it takes from the press until it is on the screen.

```sh
node scripts/feel.mjs target/release/alcova 25 --json before.json     # about 3 minutes
node scripts/feel.mjs target/release/alcova 25 --than before.json     # after a change, on the same computer
```

Chromium 151 without a window, 1440 × 900, 8 threads, server on the same computer, 25 rounds. Cold is a browser that has
never been here; warm does the same again.

| | Median | 95% | Of which server | Page | Sent |
|---|---|---|---|---|---|
| Choose a filter, cold | 179 ms | 219 | 7 | 173 | 104 KB |
| Choose a filter, warm | 57 ms | 80 | 6 | 52 | 2 KB |
| Jump down the list, cold | 245 ms | 307 | 6 | 240 | 155 KB |
| Jump down the list, warm | 6 ms | 13 | 0 | 6 | 0 |
| Open a scene, cold | 72 ms | 103 | 19 | 53 | 167 KB |
| Open a scene, warm | 50 ms | 59 | 14 | 32 | 3 KB |
| First picture of a video after Play, cold | 100 ms | 162 | 0 | 100 | |
| First picture of a video after Play, warm | 66 ms | 118 | 0 | 66 | |
| Back to the list, cold | 38 ms | 57 | 6 | 30 | 2 KB |
| Back to the list, warm | 32 ms | 51 | 6 | 25 | 2 KB |

- **How steady it is.** A second run right after had every median within 3 ms, but for the first picture of a video, cold:
  84 instead of 100 ms.
- **What it notices.** With one more millisecond of work planted in each scene card, opening a scene, warm, went from 50 to
  69 ms and was marked. A jump, warm, went from 6 to 14 ms and choosing a filter from 57 to 66: less than 10 ms, so not
  marked. A server built without optimising wasn't noticed: 150 scenes are too few to make a server slow. `scripts/speed.py` is for that.
- **Where the time goes.** Nearly all of a cold step is the page, mostly pictures: the server makes them smaller, sends them
  and the browser draws them. Their time counts as page here, as they aren't among the questions.
- **Play on its own.** The video has been loading since the scene opened, so this is from Play to its first picture, not from
  opening the scene. It is VP9, as the browser that comes with the tests has no H.264.
- **Not measured:** a phone, a network, Firefox and Safari, a large library, and video that has to be converted.

**Decided.** Run it before and after a change to loading, cards or the player (#25 to #30), and once before each release
against the release before, always on one computer with nothing else busy. A step is slower when its median is both 20% and
10 ms more, twice in a row; `--than` marks the first half of that. Not as a check on pull requests: GitHub's computers differ
more from run to run than most changes do.

**0.4.0 against 0.3.0** (2026-12-29, the program from the release image, 12 rounds, twice). Other work on the computer moved most
steps by up to 50 ms from run to run, both ways. One was slower every time: a jump down the list, warm, took 22 and 35 ms instead of 7.
That is the moving sky of Aurora, the new main theme, drawn without a graphics card: with a plain background it took 8 ms. Not measured
with a graphics card.

### Where that time goes
For [P6](https://github.com/mrx-31415/alcova/issues/106): the same steps, with the browser's own record of what it worked on.

```sh
node scripts/feel.mjs target/release/alcova 20 --where     # about 3 minutes
```

Every moment of a step counts once: what the page was working on, or else what it was waiting for. The biggest, in the median
of 20 rounds, on the computer and with the browser of the table above:

| | Step | Main, two runs | Pictures sent at once |
|---|---|---|---|
| Waiting for pictures | Jump down the list, cold | 88 and 75 ms | 14 ms |
| Waiting for pictures | Choose a filter, cold | 63 and 63 ms | 13 ms |
| Waiting for the screen | First picture of a video, warm | 56 and 58 ms | 46 ms |
| Waiting for the screen | First picture of a video, cold | 44 and 60 ms | 49 ms |
| The browser itself | Jump down the list, cold | 49 and 48 ms | 52 ms |
| Script | Choose a filter, cold | 39 and 40 ms | 39 ms |

1. **Pictures took 41 ms to send**, whatever their size: the system held the last part back until the browser had confirmed
   the first. Sending at once makes that 6 ms. In a comparison without the record, a cold jump went from 266 to 161 ms and a cold
   filter from 199 to 141.
2. **The first picture of a video** is mostly waiting for the browser to decode and show it. The page itself does little then.
   Left as it is.
3. **A cold jump** is then the browser's own handling of about 40 pictures, drawing and layout, each around 30 to 50 ms. Fewer
   or smaller cards at once would help; worth a try with #25 (loading ahead).

- **The server is not what one waits for:** it answers each question in 2 to 5 ms with this library.
- **How steady it is.** Between the two runs on main the same costs came out on top, most within 5 ms, and the first picture of a video,
  cold, 16 ms apart.
- **What it doesn't say.** "The browser itself" is work Chromium names no further. How the server's few milliseconds divide between
  the database and the rest isn't measured. Keeping the record costs time, so compare with `--than`, not with these.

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

## 14. A badge plugin with least privilege
[The trial](../experiments/12-wasm-plugins/README.md#a-badge-with-least-privilege), extended for
[X1](https://github.com/mrx-31415/alcova/issues/37): a plugin puts a short label on a scene card. It gets its own
interface, [`wit-badge/badge.wit`](../experiments/12-wasm-plugins/wit-badge/badge.wit), with nothing to call:
no other scenes, settings, fetch, log or edits. It receives a projection of one scene with only the fields its
manifest asked for and the person granted, and returns plain text of at most 24 characters with a meaning
(plain, good, bad). Same machine and wasmtime 51 as section 13.

```sh
cd experiments/12-wasm-plugins
cargo build --release --target wasm32-wasip2 -p quick-rate -p misbehave -p badge-length -p badge-misbehave -p badge-greedy
cargo test --release -p host
cargo run --release -p host
```

The tests and the run both fail with an error status if any row below stops holding.

| | |
|---|---|
| Size of a badge plugin | 80–82 KB |
| Reading 7 manifests, compiling and checking the 2 valid components | 92 ms; 21–29 ms a component |
| One badge: a new instance, the projection, the call and the label check | 27–31 µs (the trial's new instance and call: 30 µs) |
| A scene the person can't see, refused before the plugin | 9 ns |

| Fixture | What happened |
|---|---|
| Visible scene, plugin chosen and granted | The label and meaning, from exactly one instance and one call |
| A missing scene and a hidden one | The same built-in badge and the same reason; no instance. The host doesn't tell them apart |
| No provider chosen, a grant missing or partial, or a grant for another plugin | Built-in badge, no instance |
| Manifest for another interface version, an unknown read (`scene.rating`), an unknown field (`default = true`), a path for a file, or two plugins with one ID | Refused when loading, before compiling; both plugins of a duplicate ID go, so the order of installing never decides |
| A component that imports Alcova's action host (other scenes, fetch, log) or sockets | Refused when loading, before running. Without that check the badge linker still can't link it |
| A plugin that asks for tags and duration, on a scene with a title, a file and a rating | It sees tags and duration only. The interface has no field for anything else |
| Panic, endless loop, memory past 64 MB, a 4 MB label, a newline, a right-to-left override or an empty label | Built-in badge after 0.2 ms, 41–45 ms, 24 ms, 3.5–3.9 ms; the next call from a fresh store works |
| One plugin, two accounts | Every call starts at the plugin's first call; one person's grant and scenes never reach the other's calls |

A badge gets 5 ticks of the shared 10 ms clock (40–50 ms), not the second an action gets: it is drawn on
every card. At 30 µs a card, 50 cards cost 1.5 ms on one core.

**What this does not show.** Native workers (heavy work, section 13's other kind) have none of this: a process
the server starts can read any file and reach any site its user can, unless the operating system confines it
(namespaces and seccomp on Linux, AppContainer on Windows, the sandbox on macOS). That is
[X5](https://github.com/mrx-31415/alcova/issues/41)'s question. Nor does it show plugins in other languages,
async hosts, or what a real server's grant screen looks like.

**Still to decide before plugins reach the real app:**
- Where grants live and who gives them: per person, per server or both; and taking one back while a list is open.
- How a component is installed and updated without a public index ([X3](https://github.com/mrx-31415/alcova/issues/39)),
  and whether its compiled form is kept on disk (0.3 ms to load instead of 25 ms to compile).
- A label is copied out of the plugin before it is checked, so one call can make the host hold up to the plugin's
  64 MB. Bounded, but a lower limit needs reading the result before lifting it.
- Pooling instances (2 µs a call instead of 30 µs) would keep a plugin's memory between calls; only per person, if ever.
- Whether a badge may say why it refused, and what the log keeps: today a refused badge is quiet.
- The rest of the interface as data (actions, forms, settings) through the same manifest, grants and checks.

**Recommendation.** Keep the badge's shape for every read-only slot: a separate interface with no imports,
a projection built from manifest reads that the person granted, everything refused before an instance exists,
and a fresh store per call. It costs about as much as the trial's calls. Do not load plugins in the server
until grants, installation and native confinement are decided.

## 15. Plugin work in a supervised process
[The trial](../experiments/13-supervised-worker/README.md), for [X5](https://github.com/mrx-31415/alcova/issues/41):
the other kind of plugin from section 13, a program the server starts and watches, as AutoSeek would be. A fake
detector stands in for the model. It speaks the protocol, "finds" two events in a made-up 8-second clip, and its
settings make it misbehave. Same machine as section 12.

```sh
cd experiments/13-supervised-worker
cargo test --release
cargo build --release && ./target/release/trial
```

| | |
|---|---|
| Starting a worker, one job, stopping it | 0.9–1.1 ms |
| One job on a running worker: start, four progress lines, a result | 46–53 µs |
| A crash noticed, and the next job on a new worker | 0.3 ms, then 0.9–1.4 ms |
| A cancel the worker answers | 15 ms (the fake looks every 5 ms) |
| A cancel it doesn't answer, killed after the grace | 206 ms with a 200 ms grace |
| A hung worker, found and replaced | 506 ms with 300 ms of silence allowed and 200 ms of grace |

The 18 tests pass on every run, and the trial fails with an error status if an outcome changes:

| The worker… | What happened |
|---|---|
| Runs a job | Four progress steps, two proposals, the same process for the next job |
| Is cancelled | Answers within the grace and is kept |
| Sends its result after the cancel | The result is ignored and logged; the job stays cancelled |
| Ignores the cancel | Killed after the grace; the next job starts a new worker |
| Hangs, or a job runs past its deadline | Timed out. A worker that then answers the cancel is kept, one that doesn't is killed |
| Crashes | The job fails, and the next job starts a new worker. After 4 starts in a minute it is left off |
| Writes garbage, a 1 MB line, 100,000 progress lines, progress going back, or a result for a job it wasn't given | Killed at the first such line; the job fails and the next works |
| Sends its result twice, then an error | The first result counts; the rest arrive during the next job and are ignored and logged |
| Proposes times before 0, after the end, or ending before they start, empty labels, control characters or the same moment twice | Each refused with the reason; the valid ones stand |
| Proposes 2,000 moments | The job fails (at most 1,000); the worker is kept |
| Writes 12 MB to stderr | 50 lines of at most 300 characters are kept |
| Starts a program of its own, then hangs | Killed with its process group: the child goes too. Without the group kill the child keeps running |
| Speaks protocol 2, or never says ready | Not used |
| Reads its environment | Finds none |

Proposals only wait for review. A repeated job lists each moment once, and confirming one hands it back for the
server's edit path, with its undo. The trial writes no moments.

**What the operating system still has to do.** The supervisor controls what the worker says, not what it does:
- **Files.** The worker can read and write anything its user can: the library, Alcova's database, the keys.
  It should see only its own folder, its model files and the job's input, read-only. Linux has Landlock or a mount
  namespace (bubblewrap), macOS has the sandbox and Windows has an AppContainer.
- **Network.** It can reach any site. A worker that needs none should run without network (a network namespace on
  Linux). One that downloads its models needs a separate, explicit step.
- **Graphics card.** It needs the device files (`/dev/nvidia*`, `/dev/dri`) and the driver's libraries, so a sandbox
  must let those through. A card's memory can't be capped from outside; only one job at a time per card can be.
- **Memory and processor.** Nothing caps them here. Address-space limits break GPU drivers, so a cgroup on Linux and
  a job object on Windows are the tools. Both also stop everything the worker started. The process group used here
  exists only on Linux and macOS, and Windows needs a job object to stop a worker's own programs.
- **Environment.** Emptying it works on Linux. On Windows some programs need `SystemRoot` and a few other variables.

**Recommendation.** Keep protocol 1 for every worker plugin. Run each worker's jobs through the server's job lanes,
one job at a time per worker, so progress, cancel and the log come for free. Treat what a worker returns like
what a WebAssembly plugin returns: checked by the server, proposed and never applied on its own. Don't ship a
worker plugin until each system's confinement above is chosen and tested the same way, with a fake worker
that tries to read the library, reach a site and use too much memory.


## 16. Moving portraits as a plugin
[The plugin](../experiments/14-moving-portraits/README.md), for [X11](https://github.com/mrx-31415/alcova/issues/100):
a worker plugin that turns a performer's photo into a loop of 3.5 to 5 seconds, with a camera drift with parallax, a
head sway with the hair, a blink, and optionally a soft smile. It speaks protocol 1 from section 15 and hands its
clip over as [plugin-made media](v1/plugin-media.md) says. Tested only with four public-domain paintings and cases
made from them; same machine as section 12, models on 4 threads, no graphics card.

```sh
cd experiments/14-moving-portraits
plugin/setup.sh
plugin/venv/bin/python -I -m unittest discover -s tests -v
plugin/venv/bin/python -I checks/measure.py --frames report --json report/measure.json portraits/*.jpg
python3 checks/in_alcova.py ../../target/release/alcova
```

![Six frames of each loop](../experiments/14-moving-portraits/report/mona-lisa.jpg)
![](../experiments/14-moving-portraits/report/durer.jpg)
![](../experiments/14-moving-portraits/report/pearl-earring.jpg)

**Cost per portrait**, with the models loaded once (4.3 s, about 1 GB):

| Portrait | What moved | Analysis | Frames | Encoding | Total | Clip |
|---|---|---|---|---|---|---|
| Mona Lisa, 342×512 | everything | 2.8 s | 0.5 s | 0.5 s | 3.8 s | 99 KB, 3.7 s |
| Dürer, 370×512 | everything | 2.9 s | 0.6 s | 0.5 s | 4.0 s | 79 KB, 4.1 s |
| Pearl Earring, 432×512 | everything | 3.2 s | 0.8 s | 0.6 s | 4.6 s | 130 KB, 4.3 s |
| Pollaiuolo, 342×512 (profile) | camera only | 0.4 s | 0.2 s | 0.7 s | 1.2 s | 161 KB, 4.8 s |
| A changed setting, any of them | | from the store | | | 0.9–1.3 s | |
| With the soft smile | everything and a smile | | | | 21 s; the first 31 s | 71–115 KB |

The worker's peak memory is 1.7 GB, 4.8 GB with the smile (PyTorch and LivePortrait). Targets were under 10 s,
under a minute with the smile, and under 200 KB for 4 s at 512 pixels. Each photo's analysis takes 0.7–1.5 MB in
the store. Inside a real Alcova, from turning the plugin on to a served clip took 10 s, model loading included:
the server checked the clip, kept it, and served it as `video/mp4; codecs="avc1.640015"`.

**Does the hair move with the face?** Every frame is aligned to the first on the face, and the mean grey-level
difference left over the hair is measured. The check leaves some on its own (resampling and landmark jitter), more
the more the face moves, so each loop is compared with a rigid motion of the same size: a rigid zoom of the picture
for the loop without the sway, and the whole picture swayed as one piece for the loop with it.

| Portrait | No sway | Rigid zoom | With sway | Rigid sway | One warp over everything |
|---|---|---|---|---|---|
| Mona Lisa | 2.04 | 1.66 | 4.21 | 3.83 | 4.87 |
| Dürer | 2.43 | 1.76 | 3.84 | 3.21 | 3.73 |
| Pearl Earring | 1.48 | 1.42 | 4.62 | 5.52 | 8.72 |

The loops stay within 0.4–0.6 of their rigid baseline. What is left is the background moving behind
semi-transparent outer strands, which a real camera shows too: it appears without the sway as well (Dürer: +0.7 over
the zoom). One warp over the whole picture, how the earlier trial started, is clearly worse where the background is
light (Pearl Earring +4.1, Mona Lisa +0.7). Against Dürer's black background the check can't tell them apart.
Mutation: a head mask without the hair (the head moves, the hair stays) raises Dürer's excess from 0.63 to 2.93 and
fails the test.

**Stretch.** The worst local stretch of the person's warp, beyond the frame's own zoom, is 0.15–0.17, in the band
where the swaying head meets the still body (neck and collar). The smallest local area ratio is 0.84: nothing folds
or tears. With the hair mutation above the stretch rises to 0.20 and also fails.

**What it skips**, each tested on the paintings or on a case made from them:

| The photo has | What moves |
|---|---|
| One face, turned at most 40 degrees (Pearl Earring is at 32) | Everything |
| Eyes already closed (made by closing Mona Lisa's lids) | All but the blink |
| A true profile (Pollaiuolo: MediaPipe finds no face) or a face reported as turned further | The camera drift only |
| Two faces of similar size, side by side | The camera drift only |
| A face under 12% of the height, or no face (noise) | The camera drift only |
| A long side under 256 pixels | Nothing |

**The soft smile** is LivePortrait's own expression edit, rendered as two keyframes (neutral and the smile) with no
head pose, and morphed along optical flow. It peaks half a loop after the blink.
LivePortrait finds the face with InsightFace, whose weights forbid commercial use. MediaPipe's 478 points replace
it, and LivePortrait's crop accepts them as they are. A trace of the files opened shows that InsightFace's weights
are never read, only its Python code (MIT), which FasterLivePortrait imports. The smile needs PyTorch and about
3 GB more memory, so it stays a separate download.

![The soft smile](../experiments/14-moving-portraits/report/mona-lisa-smile.jpg)

**Found along the way**
- FasterLivePortrait prints to stdout, which ends a worker under protocol 1 ("not a message"). The worker now keeps
  a copy of stdout for protocol lines and points descriptor 1 at stderr, so no library can write into the channel.
- Loading the models takes 4.3 s, and 12 s more with the smile, while the server waits at most 10 s for ready.
  The worker says it is ready at once and loads with the first job, which reports progress meanwhile.
- Alcova doesn't tell a plugin how much store it was granted. The plugin repeats its manifest's 2 GB and drops the
  oldest analyses beyond 1.8 GB. The input should carry the granted size.
- The seed comes from the photo's hash, as the input carries no performer ID. One photo always moves the same way; a
  new photo also gets new motion. That is fine, and the plugin learns nothing more about the library.
- Cubic resizing pushed the filled background's depth outside 0..1, and storing it as 16 bits wrapped the negative
  values. About five pixels in a thousand then came back more than 10 grey levels off, up to 106. The store test
  found it.
- Headwear counts partly as hair (Pearl Earring's turban), so a hanging cloth sways with the head. It reads well.
- MediaPipe runs on TensorFlow Lite, a second inference stack next to ONNX Runtime. Its face landmarker and
  segmenter have ONNX ports that weren't tried here.
- The launcher is a shell script that runs the system's ffmpeg: Linux and macOS only. A release would bundle an
  encoder and a Windows launcher.

**Recommendation.** Offer the base loop to everyone as a plugin: about 4 s and 100 KB a portrait on a CPU, nothing
sent anywhere, with skip rules that never make a bad loop. Keep the smile as a separate download for favourites or
for a worker with a graphics card ([X12](https://github.com/mrx-31415/alcova/issues/101)), because of the 4.8 GB.
Before shipping: add the granted store size to the job input, port MediaPipe's two models to ONNX for one inference
stack, bundle an encoder, and confine the worker as section 15 lists, since it reads nothing but the photo and needs
no network.

## 17. Sending changes back to Stash
[The prototype](../experiments/15-stash-send/README.md), for [H7](https://github.com/mrx-31415/alcova/issues/23):
how Alcova could send what changed here back to a connected Stash without overwriting anything, losing a change or
sending one twice. It builds on the links by Stash id from H8 and on the value both sides last agreed on, per field,
from the sync in [H9](https://github.com/mrx-31415/alcova/issues/87). Tried only offline, against a writable made-up
Stash that uses Stash's names for its reads and writes (`findTag`, `tagUpdate`, `sceneUpdate`, `sceneAddPlay` and so
on) and can be told to fail in each way below. Nothing in the server writes to Stash.

```sh
cd experiments/15-stash-send
python3 -m unittest test_send.py -v                          # 17 cases, about 5 s
python3 report.py ../../target/release/alcova > report.md   # the dry run from a real Alcova
```

**The dry run.** A new Alcova copies the made-up Stash. Then, in Alcova, a tag is renamed, a scene retitled and
another rated; in Stash meanwhile the retitled scene gets another title. What sending back would do:

| What | Stash has now | Alcova has | Then |
|---|---|---|---|
| scene 1: rating | null | 80 | would be sent |
| scene 2: title | "Windy Night" | "Windy Evening" | changed in Stash too: needs a choice, nothing sent |
| tag 1: name | "Beach" | "Beach day" | would be sent |

The dry run made no write, and Stash's database file is byte for byte as it was.

**How it works.** Stash has no conditional writes and no idempotency keys, so the safety is on Alcova's side.
What is sent is a field whose value here differs from the agreed one, on an item still linked and not gone, with no
choice waiting. Each send:

1. **Reads the item from Stash just before writing.** Stash still has the agreed value: write. Stash has the new
   value already: nothing to write, and both agree. Anything else: Stash changed it too, so nothing is written and
   the next sync asks for a choice. The item is missing: it is gone. Its creation time differs from the one kept
   when it was linked: the id now names something else, and nothing is ever written to it.
2. **Journals the write before making it**, with a key of its own, the value before and the value after.
3. **Writes, then reads it back.** Only a read-back with the new value counts as sent; only then does the agreed
   value move, so the next sync doesn't take the send for a change in Stash.

The states of one send, and what moves it on:

| State | Means | Next |
|---|---|---|
| planned | Changed here since both agreed | read: `send`, `already`, `changed`, `gone` or `reused` |
| sending | Journaled, being written | answer and read-back with the new value: `sent`; no answer or a 5xx: `unsure`; an error: `refused`; key refused: `waiting` |
| sent | Stash has the new value; agreed moved | done |
| already | Stash had the new value | done, agreed moved, no write |
| unsure | The answer was lost | retry reads first: new value there: `sent`; old value: written again; else `changed` |
| waiting | The key was refused, or Stash couldn't be read | retry once a key works, from the start |
| refused | Stash said no, with its reason | shown; not retried |
| changed | Stash changed it too | a choice at the next sync; not written |
| gone, reused | No item, or another item, under that id | not written |

**Each way it can fail**, each a test against the made-up Stash:

| What happens | What it does | Test |
|---|---|---|
| Stash changed the value between the dry run and sending | Not written; a choice | `a_value_stash_changed_meanwhile_is_not_overwritten` |
| Stash has the same new value already | No write; both agree | `stash_having_the_same_value_already_needs_no_write` |
| The id names another item now (Stash restored from an old backup, or the id reused) | Never written | `an_id_that_names_something_else_now_is_never_written` |
| The item is deleted in Stash | Not written; the sync marks it gone | `an_item_gone_from_stash_is_not_written` |
| The key stops working | The batch stops; nothing counts as sent; picked up once a key works | `a_lost_key_stops_everything_and_nothing_counts_as_sent` |
| The answer is lost, but the write landed | `unsure`; the retry finds it there and writes nothing | `a_write_whose_answer_was_lost_is_not_made_twice` |
| The answer is lost, and the write didn't land | `unsure`; the retry writes it, under the same key | `a_write_that_timed_out_without_landing_is_made_on_retry` |
| The answer is lost, and Stash then changes the value | A choice; not written | `a_retry_after_stash_changed_the_value_becomes_a_choice` |
| Stash refuses one value (a tag name it has already) | Kept with Stash's reason; the rest of the batch goes on | `a_refusal_is_kept_with_stashs_reason_and_the_rest_goes` |
| A batch fails halfway (server errors) | What was sent stays sent; the batch stops; the rest goes later, none twice | `a_batch_that_fails_halfway_keeps_what_was_sent_and_finishes_later` |
| Plays, with a lost answer in between | Only added, only the owner's, only newer ones; found by time, never twice | `plays_are_only_ever_added_and_never_twice` |
| Alcova stops while sending | The journal still says `sending`; the retry reads first, as for `unsure` | (same path as `unsure`) |

**Undo and corrections.** Undoing a change in Alcova before it was sent leaves nothing to send, since the value is
back at the agreed one. Undoing it after it was sent makes a new change, from the sent value back to the old one,
which goes like any other (`undo_before_sending_sends_nothing_and_after_sending_sends_the_old_value_back`). So undo
in Alcova never reaches into Stash by itself: it only ever produces a correction that is checked and sent the same
way.

**How each kind of data would go.** The prototype sends a tag's name, a performer's name, a scene's title and the
owner's scene rating. The rest follows the same rule, with these differences:

| Data | Stash write | Note |
|---|---|---|
| Plain fields of scenes, performers, studios, tags | `sceneUpdate`, `performerUpdate`, `studioUpdate`, `tagUpdate` | As above. |
| Lists: a scene's tags and performers, other names, links | the same, whole list | Stash replaces the whole list, so the read-before-write compares the whole list too. |
| Ratings, favourites | `rating100`, `favorite` | The owner's only: Stash has one user (`only_the_owners_rating_is_sent`). |
| Plays and Os | `sceneAddPlay`, `sceneAddO` with times | Events: only added, checked by their time. Removing is never sent. |
| Moments: changed | `sceneMarkerUpdate` | As fields. |
| New moments, new tags | `sceneMarkerCreate`, `tagCreate` | A create can't be checked by its value. Before a retry, look for it by scene, time and tag, or by name, and link what is found. Not tried. |
| Deletions | `tagDestroy` and others | Only while sending is on, each as its own confirmed step. Not tried. Files are never deleted. |

**Limits.** Stash can't make a write conditional, so between the read and the write, a few milliseconds, an edit in
Stash can still be overwritten. The journal keeps what was sent and when, so such a case can be found and put right
by hand.
Telling a reused id needs the creation time Stash had when the item was linked, which Alcova doesn't keep yet: the
report takes it from the made-up Stash's database. The made-up Stash follows Stash's names, but its error texts and
the exact form of its timestamps haven't been checked against a real Stash. Plays are matched to the second.
Creating items and deleting them weren't tried.

**Recommendation.** Build sending back this way:
- Keep the journal as a table in Alcova's database, and move the agreed value in the same transaction that marks a
  send as sent.
- Keep Stash's creation time in `stash_links` when an item is linked. Fill it in from the next sync's data for links
  made before.
- Send as part of the Stash job, straight after a sync, so the read is fresh and the choices are known.
- Stop the batch on a lost answer, a server error or a refused key, and retry with the next sync.
- Turning sending on shows this dry run first, with the same words.
- Show each send under Changes, with what it replaced in Stash.

Start with fields, lists, ratings and favourites, plays and Os. Creating and deleting items in Stash come after,
each with its own confirmation, once the field sends have run on a real Stash for a while.
## 18. Plugin work on another computer
[The trial](../experiments/16-remote-worker/README.md), for [X12](https://github.com/mrx-31415/alcova/issues/101): a
plugin's jobs taken by a worker elsewhere, such as a computer with a graphics card that is only on now and then. The
server side is in Alcova ([Workers on other computers](v1/plugin-media.md#workers-on-other-computers)); the worker is
a small program that runs the plugin's own folder unchanged and talks to Alcova over HTTP. After review it knows no
kinds of job: a job names its files, and the worker hands back the plugin's files and its result line, which the
kind checks. This is stage 1 of [workers](v1/workers.md).

```sh
cd experiments/16-remote-worker
python3 check.py ../../target/release/alcova
```

With experiment 14's moving-portraits plugin behind the worker and Alcova on loopback, same machine as section 12:

| | |
|---|---|
| Set to run elsewhere, before a worker comes | The job waits; nothing runs here |
| A worker comes, takes the job and hands back the clip | 10.0 s, model loading included (25.2 s on a busier machine after the rework). The clip was checked and served like one made here: 112 KB, H.264, 342×512, 4.46 s |
| The worker is killed holding a job, set to run elsewhere | The job stays with the dead worker until its lease runs out (60 s), then waits again |
| The same, set to "either" | Made here 130 s (142 s after the rework) after the worker died: the lease ran out, and the server waited until no worker had asked for two minutes |

The server's tests play the worker directly:

| The worker… | What happened |
|---|---|
| Takes a job | Gets its kind, the plugin's input and settings, a lease token, and the file it reads (`photo`) by hash and size; the file only through the token, whole or in ranges, and no other name. Its progress and notes show under Background work |
| Hands back a clip | The file, then the result line naming it: checked and kept as if made here; the job ends. A second result, or more progress, is answered 410 |
| Sleeps past its lease | The job waits again. Its late progress and clip are answered 410 and dropped; another worker takes the job with a new token |
| Is removed while it holds a job | The job waits again, and its key opens nothing |
| Sends a clip of 500 KB, a file that isn't a clip, one with sound, or a result naming a path | 413 or 422 with the reason; the job fails with it |
| Sends progress that goes back | 400; the job fails ("broke the rules") |
| Ends with an error, or with nothing to make | The error is the job's failure, control characters taken out; "nothing" ends it well |
| Uses its key as an API key, on any other request, or on another plugin's lease | 401 for the first two, 410 for the lease. Another plugin's worker gets none of this plugin's jobs |
| Hears the plugin was turned off or set to run here | `cancel` in the answer to its next progress, and the job ends as cancelled |

**Found along the way**
- A lease of 60 seconds needs word from the worker at least that often, and a plugin loading its models says nothing
  for longer (37 s on a busy machine in section 16). The worker sends the last progress again every 20 seconds.
- A worker that is about keeps "either" jobs from running here for two minutes after it last asked, so a job lost to
  a dead worker takes about two and a half minutes to run here. Shorter means work started here while the worker
  only waits between polls; a worker that says goodbye when it stops would end that wait at once.
- Worker requests skip the browser checks (session, origin): they carry their own key in a header a page from another
  site can't send, and the key opens only these requests.
- Progress pictures stay local for now: a worker sends notes, not pictures.

After review, worker machines are added once under Background work and each plugin picks the ones it uses, rather
than one key per machine and plugin: the machine is the thing a person sets up, and a machine with a graphics card
serves every plugin that needs one.

**Recommendation.** Keep this design: one key per worker machine, leases renewed by progress, everything checked
by the server, and the same plugin folder on both sides, so there is nothing new for a plugin to support. Before
shipping: confine the worker program on its computer as section 15 lists, let a worker say goodbye, and send its
progress pictures. Running the soft smile on the GPU box is the first real use.

## 19. Your own theme
For [U8](https://github.com/mrx-31415/alcova/issues/36): a theme made on the device, from pickers under Settings, Look
or from a small TOML file, on top of the [ready-made themes](decisions.md). The checker is `server/web/src/lib/custom.ts`
and its cases are in `custom.test.ts`.

```toml
alcova-theme = 1
name = "Harbour"
by = "ada"              # who made it, if it says
based-on = "ember"      # whatever the file leaves out comes from here

[dark]                  # the same names as themes.css: bg bg2 up ink dim line accent on accent2 accent3 …
accent = "#ff8a3d"

[light]
accent = "#c2410c"

[shape]
corners = 10            # 6 to 20; buttons, fields and bars round in step
blur = 0                # how see-through the top bar is, 0 to 40
headings = "condensed"  # normal, condensed, narrow
font = "serif"          # archivo, serif, mono: only what the device has
capitals = true
```

```sh
cd server/web && npx vitest run src/lib/custom.test.ts
npx playwright test -g "your own theme"
```

| Case | What happens |
|---|---|
| Minimal file: version and name | Today's look under that name |
| Unknown version, or none | Refused: "Theme files of version 2 are unknown here" |
| `url(…)`, `var(…)`, `red`, a `;` or `}` in a value | Refused, line by line; nothing from the file is used |
| A key, section, base or choice this version doesn't know | Left out and said; the rest is used, so a file from a newer version still opens |
| Partly broken file | Every problem listed at once; the theme in use stays |
| Text on its background under 4.5 to 1, accents and marks under 3 to 1, in dark or light | Kept, with a warning naming the pair and both numbers (#36 first asked for a refusal; a warning leaves the choice to the person) |
| A see-through colour | Laid over the page before it is measured |
| The twelve ready-made themes | Pass the same pairs; five colours moved slightly to get there |
| Reload | The kept theme is on the page before the app starts, like the others |
| Remove, or a stored theme that no longer passes | Back to Alcova |

The file can hold nothing but hex colours, numbers in a range and words from a short list, and the page's rule is
built from those and from the values the app's own stylesheet gives the base theme. So there is no way to ask
another site for anything, nor to write CSS of one's own; the browser test fails on any outside request.

**Transparency and fonts.** Keep `blur` and the alpha in a colour, measured over the page. Leave fonts to the three
families every system has, so a theme never downloads one; a font of one's own would have to be a file kept with
the theme, which is for later.

**Recommendation.** Ship it per device, as here. A shared list of themes others made fits the same file, so a
registry only has to hand out files that this checker reads; plugins need more than that and are their own question.

## 20. What else from Stash is worth storing
For [F18](https://github.com/mrx-31415/alcova/issues/63): a table to decide from, before anything is built. It follows from
the [field by field comparison](v1/stash-filter-reference.md), the [schema](../server/migrations/001.sql) and the tables a
copy moves (`MOVED` in `server/src/stash.rs`). The effort is an estimate, not a measurement.

Two different things are often asked for as one. **Finding scenes by something** needs only the relation to a scene. **A page
of its own** needs lists, pictures, editing and tidying as well, and is far more work. The table is about the first.

| | What | There today | Missing | Who may see it | Effort | A question it would answer |
|---|---|---|---|---|---|---|
| 1 | **Studios**: name, tree, links, missing details | All of it, and a page | Conditions on that page, as Tags has | A studio with a scene one may see, as now | Small. The list is sent whole, so it filters in the browser | Which studios have no link to a database, or one scene only? |
| 2 | **Folders** | Path of every file | A folder to choose, with those below it. `path` *contains* also finds the word elsewhere in a path | The library a folder is in. Folder names of other libraries must not be listed | Small | What is in this folder that has no studio? |
| 3 | **Custom fields** | Moved from Stash with their type, on scenes, performers, studios and tags. Shown nowhere | Showing them, their names as a list, conditions | As the item they are on. The names of fields too: a name used only on hidden scenes must not be listed | Medium. Types need care, see below | Which scenes have "shelf" above 4? |
| 4 | **Captions** | Nothing. Stash's list of caption files stays behind | A table, finding them in a scan, and showing them in the player | As their file | Medium, most of it in the player | Which scenes have English subtitles? |
| 5 | **Groups of one's own** (series, films): a name, a picture, scenes in an order | Nothing | Tables, a page, adding scenes from a scene or a selection, a condition, undo | A group with a scene one may see. Its scene count only of those | Medium. Close to what studios have; the order is new | What is the next part of this series? |
| 5b | **Groups from Stash** | Nothing. They stay in Stash, and the copy says how many | The copy, two-way sync, a group inside another | The same | Large, most of it in the sync | Which parts of this series are missing? |
| 6 | **Galleries and images** | Nothing. The same | A second kind of library: scanning, archives, pictures, a viewer | A library of their own | Very large | Which scenes have a gallery? |

**Decided.** Studios (1) and folders (2) come first: everything is stored, and both answer questions about tidying. Then
groups of one's own (5), without Stash. Copying and syncing them (5b) can follow if they are used there: the preview of a
copy tells how many there are, so the tables should leave room for it. Custom fields (3) are shown before they are filtered
on, as nobody can check a filter on something they can't see. Captions (4) are worth it for watching, not for filtering.
Galleries and images (6) stay in Stash.

**A custom value keeps the type it was typed with**, and SQLite orders every text after every number. With "shelf" 5, "5",
5.5, "blue" and empty on five made-up scenes:

| Asked in SQL | Finds | |
|---|---|---|
| `value = 5` | 5 | Not "5": the same to a person, not to the database |
| `value > 4` | 5, "5", 5.5 **and "blue"** | Wrong without an error |
| the same, only for numbers | 5, 5.5 | "5" is lost |
| `CAST(value AS REAL) > 4` | 5, "5", 5.5 | Right here. But "7 blue" would count as 7 |

So a filter should read a text as a number only when all of it is one. A scene without the field is a third case, apart from
one where it is empty: only the second has a row.

**A studio inside another** already works for scenes: `{"field": "studio", "op": "any", "value": [1], "children": true}`
finds the 74 scenes of Blue Harbour in the made-up library, 37 of its own and 37 of Harbour Nights below it. On a page of
studios the two should be counted apart, as Tags does.
