# stash-next

Prototype of a Stash replacement: Rust server, HTTP API, SQLite, Svelte UI. Step 1, the core.
It never writes to the media library or to Stash's folders.

## Run

```sh
(cd web && npm ci && npm run build) && cargo build --release
target/release/stash-next import copy-of-stash-go.sqlite   # once; needs data/config.toml
target/release/stash-next serve                            # prints a link with the access token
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

## Not here yet

Editing, plugin events/hooks/UI slots and per-plugin tokens (step 2), generating previews, transcoding, scrapers,
stash-box, users, images and galleries, OpenAPI.
