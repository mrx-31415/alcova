# Working on Alcova

Alcova is a fast, self-hosted home for a video library, inspired by Stash: a Rust server with SQLite, a described HTTP
API, and a Svelte web app. This file is for whoever changes the code, human or agent. **Change it in the same pull request
when something here stops being true.**

## Where things are
| | |
|---|---|
| `server/` | Version 1, the program `alcova`. **New work goes here** |
| `server/src/` | `api.rs` requests · `auth.rs` who may do what · `index.rs` filters in memory · `scenes.rs` lists and details · `play.rs` playing (with `csrc/stream.c`) · `pictures.rs` · `db.rs` · `stash.rs` the move from Stash · `system.rs` what differs between Linux, Mac and Windows · `serve.rs` start-up and the built-in web app |
| `server/migrations/` | The database. Released steps never change: add a new one |
| `server/web/src/` | One `.svelte` file per screen or part. `lib/state.svelte.ts` is what is shown, `lib/filter.ts` turns choices into a question, `lib/player.ts` the player, `lib/arrows.ts` remote controls |
| `server/fixtures/` | The made-up library for tests. Every name is invented and every picture is drawn |
| `docs/` | `decisions.md` what was decided and why, `v1/` database and API, `findings.md` measurements |
| `src/`, `web/`, `sdk/`, `examples/`, `extension/` | The finished [prototype](docs/prototype.md). A source of parts; not maintained, not tested on pull requests |
| `experiments/10-look/` | The agreed design, as a working mockup. New screens follow it |

## Commands
```sh
scripts/check.sh quick        # types, unit tests, server tests: a few seconds once built
scripts/check.sh              # everything a pull request needs, about 4 minutes
(cd server/web && npm ci && npm run build) && cargo build --release -p alcova     # the web app is built into the program
python3 server/fixtures/library.py target/release/alcova /tmp/lib                 # a library to play with
target/release/alcova --data /tmp/lib/data serve                                  # prints the link to set it up
(cd server/web && npm run dev)                                                    # live web app in front of that server
(cd server/web && ALCOVA=../../target/release/alcova npx playwright test --project=iphone)   # one kind of client
```
Needs Rust, Node 22, ffmpeg with the `libav*-dev` packages (or `scripts/ffmpeg-dev.sh`), Python 3, and for the full check
`cargo-llvm-cov` and `npx playwright install --with-deps`. `scripts/ci-setup.sh` installs all of it on an empty Ubuntu 26.04.

## Rules that tests enforce
- **Coverage only goes up.** `scripts/coverage-floor` is the least share of the server's lines that tests must reach; raise it
  when it grows. `lib/filter.ts`, `lib/format.ts` and `lib/arrows.ts` stay fully covered.
- **Every request** is in `CALLS` in `server/src/tests.rs`. That list checks that strangers get nothing, and that nobody sees
  anything from a library that isn't theirs.
- **The API description is generated.** After changing a request or type:
  `cargo run -q -p alcova -- openapi > docs/v1/openapi.json && (cd server/web && npm run types)`.
- **Filters** are compared with plain SQL written separately. A new field goes in both.
- **Every kind of client** runs `e2e/app.spec.ts`: Chromium and Firefox on a desktop, an Android phone, an iPhone and an iPad
  (WebKit), and a TV with only arrow keys. A new screen gets a test there, and has to fit without scrolling sideways.
  Any error in the page, or request to another site, fails the test.

## Rules that tests can't enforce
- The media library and Stash's folders are only ever read. Nothing is sent to other sites unless the person asked for it.
- What someone can't see doesn't exist: 404, and no count includes it. `my.` fields always mean the person asking.
- Nothing blinks: old results stay until the new ones are here.
- Lists answer in a few milliseconds with 25,000 scenes. Measure when touching `index.rs` or `scenes.rs`.
- It has to keep working on Windows, Mac and Linux, and on arm64. What only one system has gets a place of its own.
- Text in the interface is plain and short. Comments say why, not what.
- **Never commit anything from a real library:** no names, titles, pictures, paths, addresses or keys, also not in commit
  messages or pull requests. `data/` is ignored for that reason.

## Pull requests
1. Branch from `main`, change, run `scripts/check.sh`, open a pull request.
2. Its title becomes the commit, and decides the version: `feat: …` (new), `fix: …` (repaired), or `docs: refactor: test:
   perf: build: ci: chore:`. `!` after the word marks a change that breaks something.
3. When every check passes it is **merged automatically**. Make it a draft, or add the label `hold`, to prevent that.
4. release-please keeps a pull request open with the next version and its changes. Before merging it, try every system:
   `gh workflow run check.yml --ref release-please--branches--main--components--alcova`. Merging makes the release
   with the programs for Linux (Intel/AMD and arm64), Windows and Mac (Apple chips) and the image `ghcr.io/mrx-31415/alcova`. All of them have ffmpeg inside,
   built by `scripts/ffmpeg.sh`. `docker build -t alcova:try . && scripts/image-check.sh alcova:try` does the same here.
   `scripts/try.py PROGRAM` tries a program on any system. Windows, Mac and arm64 are only built and tried for a release: to do it
   for a branch, `gh workflow run check.yml --ref BRANCH`, with `-f only=mac` for one of them.
   While the repository is private, minutes are limited, and Windows counts twice and Mac ten times.
