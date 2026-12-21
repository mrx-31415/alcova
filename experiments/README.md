# Experiments

The scripts behind [`docs/findings.md`](../docs/findings.md). They are kept as a record and to measure
again, not as a test suite (that is `cargo test`). Most were written once, in a hurry, for one machine.

**Before running**
- Run from the top folder, after `cargo build --release`, with a trial library in `data/`.
- `MEDIA=/path/to/library/` (with the slash) and `STASH_GENERATED=/path/to/generated` say where the files are.
- Use a throwaway copy for anything that changes the library: `experiments/make_copy.sh data/plug`.
  Scripts that talk to a running server take `DATA` and `PORT`. Each group used its own copy: `data/big`
  (speed), `data/bulk` (edits) and `data/plug` (plugins).
- Browser tests need Playwright's Chromium, or Firefox with geckodriver.
- `WORK` (default `data/work`) holds samples and results. Nothing in `data/` is committed, because it
  contains the real library.

**State:** some scripts were recovered from a log after their test folders had been deleted, and paths
were made general. Rerun since then: `01-core/queries.py`, `07-playback/pick.py`, `07-playback/ours.py`,
`08-plugins/chaos.py` and `09-v1-schema/move.py`. The others are only known to parse. The setup around the scraper tests
(containers, networks, a Stash to compare with) isn't scripted.

## Core

| Script | What it does |
|---|---|
| [`browser.py`](01-core/browser.py) | Grid in Chromium: time to titles and pictures, scrolling, hover previews. |
| [`jobs.py`](01-core/jobs.py) | Shows what the job queue is doing. |
| [`queries.py`](01-core/queries.py) | Times the kinds of filter people use, first time and from the cache. |

## New files

| Script | What it does |
|---|---|
| [`grab_options.py`](02-new-files/grab_options.py) | Ways of grabbing 25 phash frames: one by one, in parallel, in one process. |
| [`ingest.py`](02-new-files/ingest.py) | Processes them as new arrivals and compares the result with Stash. |
| [`pick.py`](02-new-files/pick.py) | Picks 12 scenes of mixed formats that StashDB knows, to use as "new" files. |
| [`prep.py`](02-new-files/prep.py) | Removes those scenes from a throwaway copy of the database. |
| [`preview_quality.py`](02-new-files/preview_quality.py) | SSIM of our hover previews and Stash's against the original. |
| [`same_pictures.c`](02-new-files/same_pictures.c) | Are our frames bit-identical to those of the ffmpeg program? Phashes depend on it. |
| [`same_pictures.py`](02-new-files/same_pictures.py) | Runs same_pictures.c on every sample. |
| [`scaler_flags.c`](02-new-files/scaler_flags.c) | Which scaler settings reproduce ffmpeg's pictures exactly. |
| [`scaler_flags.py`](02-new-files/scaler_flags.py) | Runs scaler_flags.c on every sample. |
| [`startup_cost.py`](02-new-files/startup_cost.py) | What starting ffmpeg, opening a file and one frame cost apart. |
| [`stash_commands.py`](02-new-files/stash_commands.py) | Baseline: the same ffmpeg commands Stash runs, two tasks at a time. |

## Ten times the library

| Script | What it does |
|---|---|
| [`browser.py`](03-speed-10x/browser.py) | Times in Chromium at desktop size. |
| [`load.py`](03-speed-10x/load.py) | Several people filtering while 5,000-scene edits never stop. |
| [`make_big.py`](03-speed-10x/make_big.py) | Grows a copy of the library tenfold, with each copy matching differently. |
| [`phone.py`](03-speed-10x/phone.py) | The same as a phone: slow processor, Wi-Fi speed, touch. |
| [`sql_only.py`](03-speed-10x/sql_only.py) | What SQLite alone needs for counts, hierarchies and bulk edits at that size. |

## Bulk edits

| Script | What it does |
|---|---|
| [`ours.py`](04-bulk-edit/ours.py) | Tag and performer edits on 10,000 scenes. |
| [`phone_layout.py`](04-bulk-edit/phone_layout.py) | How much of a phone screen the filters take. |
| [`select_ui.py`](04-bulk-edit/select_ui.py) | Selecting, editing and undoing in the browser. |
| [`stash.py`](04-bulk-edit/stash.py) | The same against Stash v0.32.1, with the exact requests its own UI sends. |

## Community scrapers

| Script | What it does |
|---|---|
| [`compare.py`](05-scrapers/compare.py) | Runs each link through Stash and through the isolated helper and compares. |
| [`hostile.sh`](05-scrapers/hostile.sh) | Installs the hostile scraper in the test box and runs it. |
| [`hostile_scraper.py`](05-scrapers/hostile_scraper.py) | A scraper that tries to get out of its box, and reports what worked. |
| [`names.py`](05-scrapers/names.py) | Chooses name searches and pages that need a browser. |
| [`pick.py`](05-scrapers/pick.py) | Chooses community scrapers that match links in the library. |

## Scrapers by clicking

| Script | What it does |
|---|---|
| [`collect.py`](06-click-scrapers/collect.py) | Saves a few pages per site for offline tests. Stops at the first refusal. |
| [`replay.py`](06-click-scrapers/replay.py) | Learns from one saved page, reads all the others, and repeats with each page as the example. |

The tests of the extension itself are in [`extension/test/`](../extension/test).

## Playback

| Script | What it does |
|---|---|
| [`all_rare_files.py`](07-playback/all_rare_files.py) | Every file that needs any work, started at three places. |
| [`browser.py`](07-playback/browser.py) | Plays, jumps, reaches the end and jumps back in real Firefox. |
| [`busy.py`](07-playback/busy.py) | Conversion speed while background work runs, polite or not. |
| [`encoder_settings.py`](07-playback/encoder_settings.py) | Encoder settings and thread counts: first picture, speed and size. |
| [`firefox_bug.py`](07-playback/firefox_bug.py) | The same jumps on our server and on a plain one, to see whose fault a failure is. |
| [`limits.py`](07-playback/limits.py) | Shrinking 4K, decoding alone, and several conversions at once. |
| [`ours.py`](07-playback/ours.py) | The same for our own streamer. |
| [`pick.py`](07-playback/pick.py) | Picks up to three files of every awkward kind, which the other playback tests use. |
| [`stash_settings.py`](07-playback/stash_settings.py) | Time until the first piece of video: Stash's ffmpeg settings against better ones. |
| [`verify.py`](07-playback/verify.py) | Does every start work, decode, and keep sound and picture in step? |

## Plugins

| Script | What it does |
|---|---|
| [`browser.py`](08-plugins/browser.py) | Plugin-made covers, scrolling with badges, settings and forms at desktop and phone size. |
| [`chaos.py`](08-plugins/chaos.py) | Eleven kinds of misbehaviour, with the grid's response time measured throughout. |
| [`12-wasm-plugins`](12-wasm-plugins/README.md) | Plugins as WebAssembly inside the server: speed, size, and misbehaviour kept to the plugin. A Rust workspace of its own. |
| [`13-supervised-worker`](13-supervised-worker/README.md) | Heavy plugin work in a process the server starts and watches: the JSON-lines protocol and every way a worker can fail. A Rust workspace of its own. |
| [`14-moving-portraits`](14-moving-portraits/README.md) | A worker plugin that makes moving performer portraits: the skip rules, the checks on hair and stretch, cost on a CPU, and a run inside Alcova. Python, with its own environment. |
| [`15-stash-send`](15-stash-send/README.md) | Sending changes made in Alcova back to a connected Stash: a dry run, a journal and read-back against a writable made-up Stash, and every way a send can fail. Python, standard library only. |
| [`16-remote-worker`](16-remote-worker/README.md) | A plugin's heavy jobs on another computer: a worker that runs the plugin unchanged, leases that run out, and the fallback here. Python, standard library. |

## Version 1

| Script | What it does |
|---|---|
| [`move.py`](09-v1-schema/move.py) | Moves a whole Stash database into the proposed tables and compares every count. |
| [`body.py`](09-v1-schema/body.py) | Works out height, breast, butt and shape groups from measurements, and how evenly they divide a library. |

## Look

[`11-file-names/`](11-file-names) measures how often a file name alone leads to the right scene.

[`10-look/`](10-look) holds the chosen design of the app, with the real library behind it:
`python3 -B experiments/10-look/server.py 8591`, with Alcova itself running on port 8590. It can only read, needs
the same access code, and takes performers and covers from a copy of Stash's data. The three directions it came
from are in the git history (commit d99c5f3). The font is open (OFL, see `fonts/LICENSES.txt`) and served locally.
