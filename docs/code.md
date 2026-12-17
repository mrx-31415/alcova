# The prototype's code

About 4,500 lines of Rust and C and a small Svelte app. It was written to answer questions, so it is
dense and lacks much a product needs. Start version 1 from the design and take parts from here.

| Part | What it does | For version 1 |
|---|---|---|
| `src/scan.rs` | Parallel scan, moves found by content, refuses mass disappearance | Keep |
| `src/jobs.rs` | Durable queue with lanes, leases, checkpoints | Keep |
| `src/index.rs`, `src/query.rs` | In-memory index, filter tree, counts | Keep; add performer fields and saved filters |
| `src/edit.rs` | Bulk edits by ids or query, returning what changed | Keep; add text fields, links |
| `src/media.rs`, `src/pass.rs`, `src/phash.rs`, `csrc/video.c` | Phash, sprites, preview and covers | Keep |
| `src/play.rs`, `csrc/stream.c`, `web/src/stream.ts` | Least-work playback | Keep; add hardware, phones from Apple |
| `src/stashbox.rs` | StashDB lookup and careful applying | Keep the rules; support several, add review |
| `src/plugins.rs`, `sdk/`, `examples/plugins/` | Plugin host and four plugins | Keep the shape; add sandbox, schedules, versions |
| `src/import.rs` | Copies a Stash database | Done: `server/src/stash.rs` |
| `src/db.rs` | Schema | Done: `server/src/db.rs`, `server/migrations/` |
| `src/api.rs` | HTTP API, one shared token | Redesign: described API, real sign-in |
| `web/` | Grid, filters, bulk edits, panels | Rebuild on a proper design; keep the grid's approach |
| `extension/` | Scrapers by clicking | Keep `core.js`; connect it to the server |
| `compat/scraperd/` | Stash's scraper engine in a box (AGPL) | Optional plugin |

**Known gaps:** no migrations, users or HTTPS; the token travels over plain HTTP; covers made by older
plugin settings aren't cleaned up; no Shift-click selection; the filters and the edit bar take too much
of a phone screen; the extension can record clicks but has no button to replay them.
