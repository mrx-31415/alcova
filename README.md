# Alcova

A modern Stash replacement: Rust server, HTTP API, SQLite, Svelte UI.
It never writes to the media library or to Stash's folders.

Version 1 is being built in `server/` and makes the program `alcova`. Everything else here is the finished prototype
(`alcova-prototype`) and the design (`experiments/10-look`), which keep working until version 1 has replaced them.
The tag `prototype-and-design` is the state before version 1 began.

- [Working on it: commands, rules and tests](AGENTS.md)
- [What the tests showed](docs/findings.md)
- [Decisions, and what version 1 contains](docs/decisions.md)
- Version 1: [the database](docs/v1/database.md) and [the API](docs/v1/api.md)
- [A tour of the code, and what to keep](docs/code.md)
- [The test scripts](experiments/README.md)

## Version 1

So far: the move from Stash, signing in, the scenes page with filters and search, playing, ratings and favourites, SFW mode,
API keys, and an explorer for the API at `/api`. Next come performers, moments and tags, then editing and metadata, then scanning.

Moving a library only looks and changes nothing without `--start`:

```sh
(cd server/web && npm ci && npm run build) && cargo build --release -p alcova
target/release/alcova --data data/v1 move-from-stash stash-go.sqlite --pictures /path/to/blobs --map /data=/mnt/videos
```

Add `--leave-tags "Some Plugin"` to leave a plugin's tags behind, and `--start` to move.
`python3 server/checks/move.py stash-go.sqlite data/v1 "Some Plugin"` then compares the result with Stash again, with
separately written rules. Then start it, and open the link it prints to choose a name and password:

```sh
target/release/alcova --data data/v1 serve
```

`data/v1/config.toml` can hold `listen = "0.0.0.0:8600"` to reach it from other devices, `hosts = ["alcova.example.org"]` for
names it is reached by, and `stash_generated = "/path/to/generated"` to show the previews Stash made. They are only read.

Or with the image of a release, which has everything in it:

```sh
docker run -d --name alcova -p 8600:8600 --user 1000:1000 -v /srv/alcova:/data -v /mnt/videos:/mnt/videos:ro ghcr.io/mrx-31415/alcova
docker logs alcova    # prints the link to set it up
```

The videos need the same path in the container as when the library was moved.

## Run the prototype

```sh
scripts/ffmpeg-dev.sh   # fetches ffmpeg 8 headers; skip if the libav*-dev packages are installed
(cd web && npm ci && npm run build) && cargo build --release
target/release/alcova-prototype import copy-of-stash-go.sqlite   # once; needs data/config.toml
target/release/alcova-prototype serve                            # prints a link with the access token
```

`data/` holds `config.toml` (see `Config` in `src/main.rs`), the database, the token and the thumbnails.
`serve --listen 0.0.0.0:8590` makes it reachable from other machines. The token travels over plain HTTP.

## Design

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

## Stash scrapers

`compat/scraperd` runs Stash's own scraper engine (pinned to v0.32.1) as a helper process: JSON lines in, JSON lines out.
It is not connected to the server yet. Build it with `CGO_ENABLED=0 go build -o scraperd .`, then build the image from the `Dockerfile`.
Scripts run under Landlock and see only their own folder and the libraries they declare. The container has no network except
through `egress.py`, which refuses private addresses. The engine is AGPL-3.0, so the helper is too.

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
