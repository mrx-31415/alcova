# The prototype

It was made to find out what is possible, and is finished. Version 1 in `server/` takes over its parts one by one; until then both
work. The tag `prototype-and-design` is the state before version 1 began. See also [what to keep from it](code.md),
[what the tests showed](findings.md) and [the test scripts](../experiments/README.md).

## Run it

```sh
scripts/ffmpeg-dev.sh   # fetches ffmpeg 8 headers; skip if the libav*-dev packages are installed
(cd web && npm ci && npm run build) && cargo build --release
target/release/alcova-prototype import copy-of-stash-go.sqlite   # once; needs data/config.toml
target/release/alcova-prototype serve                            # prints a link with the access token
```

`data/` holds `config.toml` (see `Config` in `src/main.rs`), the database, the token and the thumbnails.
`serve --listen 0.0.0.0:8590` makes it reachable from other machines. The token travels over plain HTTP.

## How it works

- **Scan** (`src/scan.rs`): `quick` stats folders and lists only changed ones; `full` stats every file; `path` does one
  folder (`POST /api/v1/scans {"path": "..."}`). Files still being written wait. If over 20% of the library disappears, nothing
  is changed unless forced. Moves are confirmed by content hash.
- **Jobs** (`src/jobs.rs`): durable rows in lanes (`scan disk cpu gpu net`). Every owner may always run one job per lane
  (except `gpu`), so nobody can block anybody else. Playback cuts background work to one job per lane.
- **Workers**: anything that speaks HTTP can claim jobs with a lease, heartbeat and checkpoint: see `examples/worker.py`.
- **Queries** (`src/query.rs`): `POST /api/v1/scenes/query` takes a JSON filter tree, for example
  `{"filter": {"all": [{"field": "tags", "op": "any", "value": [1], "children": true}, {"not": {"field": "rating", "op": "lt", "value": 60}}]}, "sort": "date", "desc": true}`.
  The id list is cached, so any page of a result is cheap.

- **New files** (`src/media.rs`): `probe` makes the scene visible, then come `thumb` and
  `assets`. `assets` makes the phash, sprites and preview in one pass (`src/pass.rs`, `csrc/video.c`): one reader per core,
  shared seeks, no decoding of pictures nothing depends on. It runs in a child process, so a bad file can't crash the server.
  Files it can't handle (rotated, very short, damaged) fall back to separate `phash`, `sprite` and `preview` jobs. Phashes are bit-identical to Stash's (`src/phash.rs`), which shared databases depend on.
- **StashDB** (`src/stashbox.rs`): off unless `stash_config` points at Stash's `config.yml`, which holds the API key. A scene is
  looked up by file hash at once, and again by phash if that found nothing. Only a single certain match is applied, only empty
  fields are filled, and `scene_sources` records where each value came from. Unclear matches are kept as `unsure`.
  `performer_genders = ["FEMALE"]` limits which performers are added.
- `alcova-prototype --data DIR ingest FILE...` processes files as if they had just arrived and prints timings. Use a throwaway DIR.

## Not here yet

Editing text fields, reviewing unsure matches, performer pages, per-plugin tokens and schedules, showing sprites in the player,
submitting fingerprints, users, images and galleries, a described API.

## Browser extension

`extension/` makes scrapers by clicking. Press the toolbar button, choose a field and click it on the page; each click is kept as several
ways to find the same thing, so one can break without the scraper failing. "Record clicks" also remembers how you got there (search, open a
result, show more), and a recipe can then run in a background tab. Recipes are data, never code. It stops when a site asks for a human check.
Not connected to the server yet. `extension/test/e2e.py` runs it in Chromium against a made-up site.

## Playback

Files play as they are when the device can handle them. Otherwise only what it can't handle is
converted: often just the sound, or nothing but the container (`src/play.rs` decides, `csrc/stream.c`
does it, `web/src/stream.ts` plays it). The work runs in helper processes that wait in advance, uses
libav directly instead of the ffmpeg program, pauses when the viewer is 30 seconds ahead, and ends
when they leave. Conversion uses the processor only for now.

## Plugins (first test)

A plugin is a folder in `data/plugins/` with a `plugin.toml` and a program that keeps running and
talks JSON lines (`src/plugins.rs`; Python gets the `alcova` helper for free). It can show badges,
add actions to scenes, have settings, and take over making covers. It describes what it wants to show
and the app draws it. `examples/plugins/` has four, one of which misbehaves on purpose.

Plugins run apart from the server with a memory limit and are started again when they fail. That
contains mistakes, not bad intentions: there is no sandbox yet.
