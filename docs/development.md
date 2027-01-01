# Developing Alcova

See [AGENTS.md](../AGENTS.md) for the shared workflow and review rules. Paths below start at the repository root.

## Where things are
| | |
|---|---|
| `server/` | Version 1, the program `alcova`. **New work goes here** |
| `server/src/` | `api.rs` requests · `auth.rs` who may do what · `index.rs` filters in memory · `scenes.rs` lists and details · `play.rs` playing (with `csrc/stream.c`) · `pictures.rs` · `scan.rs` what changed on disk · `work.rs` the queue, when to do what, and settings · `config.rs` the settings file, `config.toml`, which is where the settings are kept · `media.rs` reading a video and making its pictures (with `csrc/video.c`), in a helper process `alcova look` · `services.rs` asking StashDB and others, and their keys · `lookup.rs` what is certain, filling in and undoing · `news.rs` requests for new scenes and services · `icons.rs` icons of linked sites · `edit.rs` changing a scene by hand · `log.rs` the log kept in memory, and how long work took · `runs.rs` what each run did, for its page of results · `performers.rs` the list of performers, each one's page, and changing them · `people_find.rs` finding details for many performers at once · `tags.rs` the tags and their tree, and tidying them: merging and deleting keep all that is needed to undo them · `moments.rs` the list of moments, and their pictures and clips · `admin.rs` requests for libraries, scans, work and settings · `db.rs` · `stash.rs` the move from Stash · `stash_live.rs` the connection to a Stash, `stash_api.rs` reading it through its web API, `stash_copy.rs` its first copy into a library in use, and undoing it, `stash_sync.rs` keeping both in step after that, `stash_send.rs` sending changes made here back, `stash_leave.rs` moving for good · `system.rs` what differs between Linux, Mac and Windows · `serve.rs` start-up and the built-in web app |
| `server/migrations/` | The database. Released steps never change: add a new one |
| `server/web/src/` | One `.svelte` file per screen or part. `lib/state.svelte.ts` is what is shown, `lib/filter.ts` turns choices into a question, `lib/player.ts` the player, `lib/arrows.ts` remote controls |
| `server/fixtures/` | The made-up library for tests. Every name is invented and every picture is drawn. `videos` is in the library, `more` isn't, for tests that add a folder. `box.py` is a made-up StashDB and `stash_fake.py` a made-up Stash that answers from a Stash database file: **never ask a real one in a test** |
| `android/` | The apps for Android, in Kotlin. `core/` talks to the server and has what needs no screen. `shared/` is what both apps need: finding the server, signing in, the lock, themes, updates, and the lists and player of the TV app. `tv/` has a screen per `…Page.kt`. `phone/` shows the web pages (`WebPage.kt`) and has screens only for signing in and the lock. They use only what `docs/v1/openapi.json` describes, and take their themes from the web app's files when they are built |
| `docs/` | `decisions.md` what was decided and why, `v1/` database and API, `findings.md` measurements |
| `src/`, `web/`, `sdk/`, `examples/`, `extension/` | The finished [prototype](prototype.md). A source of parts; not maintained, not tested on pull requests |
| `experiments/10-look/` | The agreed design, as a working mockup. New screens follow it |

## Commands
```sh
scripts/check.sh quick        # types, unit tests, server tests: a few seconds once built
scripts/speed.py target/release/alcova DATA 20   # how fast, with a copy of a library of your own; about 20 minutes
target/release/alcova --data DATA serve --timings # measures speed from the start: Settings, System, Speed
node scripts/feel.mjs target/release/alcova       # how fast it feels in a browser, on the made-up library; about 3 minutes
scripts/check.sh              # full CI suite, for reproducing failures locally
scripts/check.sh server       # one part of it: web, others, program, server, browsers or reach. `program` builds what the last three use
(cd server/web && npm ci && npm run build) && cargo build --release -p alcova     # the web app is built into the program
python3 server/fixtures/library.py target/release/alcova /tmp/lib                 # a library to play with
target/release/alcova --data /tmp/lib/data serve                                  # prints the link to set it up
scripts/dev.py DATA            # shows changes as they are saved, on port 8601: screens at once, the server in about 3 seconds.
                               # Use the synthetic DATA above. Everyone on the network can open it.
scripts/check.sh android       # the apps: tests, lint and a build. Not part of the full check; needs JDK 17 and ANDROID_HOME
(cd server/web && ALCOVA=../../target/release/alcova npx playwright test --project=iphone)   # one kind of client
```
Needs Rust, Node 22, ffmpeg with the `libav*-dev` packages (or `scripts/ffmpeg-dev.sh`), Python 3, and for the full check
`cargo-llvm-cov` and `npx playwright install --with-deps`. `scripts/ci-setup.sh` installs all of it on an empty Ubuntu 26.04.

On GitHub the parts run side by side, and the browsers are spread over fifteen machines, as they take longest. The job `check`
waits for all of them and adds up which lines of the server they reached. A device never runs two tests at once, but its
tests can be on different machines, so none may count on an earlier one. Most machines make only what they need of a new
server (`SHORT_START=1`); one runs every test of that and nothing else. Add a kind of client both to `playwright.config.ts` and to the list
in `.github/workflows/check.yml`.

Ubuntu's packages for the checks, such as ffmpeg and what the browsers need, come from a copy that `main` keeps in GitHub's cache
and makes anew each week (`scripts/ci-setup.sh packages`). A job downloads its own only when there is none or it doesn't fit.

**What is slow in real use.** Switch on **Measure speed** under Settings, System, Speed, or start the server with `--timings` as
`scripts/dev.py` does. That page shows where the time went, by kind of request, one by one and by page. Each answer then has a `Server-Timing` header,
which the browser shows under Network: `wait` for its turn or a free thread, `db` the database, `out` a plugin or
the helper that cuts frames, `own` the rest. What takes 0.1 s or
more gets a line in the log that starts with `Slow`. **Save** there, or `GET /api/v1/server/timings`, has all of it by kind of request,
with the slowest questions to the database, and each page as browsers saw it. A development build is several times slower than a
release, so compare only like with like. While it is off nothing is measured. The code is `timing.rs`,
`lib/timing.ts`, `lib/flame.ts` and `Speed.svelte`.

To look into it with a script or an agent, with a key that can do everything (Settings, API):

1. `PATCH /api/v1/settings` with `{"timings": true}`, and `DELETE /api/v1/server/timings` to begin anew. Then do what is slow.
2. `GET /api/v1/server/timings`: `requests` is sorted by the time they took together. Look at `median_ms`, `p95_ms` and `count`, and at
   which of `waited`, `database`, `outside` (a plugin or the frame helper) and `own` has most of it. `queries` has the questions.
3. `GET /api/v1/server/timings/recordings?request=/plugins/&at_least_ms=200&spans=true`: single requests with each step in them, by kind
   and least time. One without a `status` was given up before the answer came, as when someone leaves a page; `given_up` counts them. The last 300 are kept, and the last 200 of 0.1 s or more, until the server stops.
4. A long `work` step says that it is Alcova's own code, not which part: read the handler of that request, or use `perf`.

No ids are kept, so which scene it was isn't known. What runs in the background is in the log instead.

**Did it become faster?** A speed test asks the same requests many times: under Settings, System, Speed, Tests, or with `/api/v1/speed`.
Use a release build and the same library for both versions. Suites and runs are files in the folder `speed` with the data.

1. `GET /speed/suites` has the suites; 0 is the one that comes with Alcova. `POST /speed/suites` makes one of your own. Only requests that
   change nothing can be in it (`GETS` and `POSTS` in `speed.rs`, and those of plugins that say `reads`). `limit_ms` is the most the typical time may be.
2. `POST /speed/suites/0/run` with `{"times": 30}` starts a run and says its number; `GET /speed/now` is null once it is done.
   Work in the background waits meanwhile. `disturbed` says that other work went on all the same, in Alcova or in other programs
   (`others` is how many processors they used). Times can double then, so run it again: no build or test next to it.
3. `GET /speed/runs/2?to=1` puts run 2 next to run 1. `change.verdict` is `faster`, `slower`, `same` or `unsure` (one of the two was
   disturbed). It counts when it is 10% and 0.1 ms or more, and too unlikely for chance. For small changes, ask 100 times, and repeat both runs. `passed` says whether all limits were kept.

4. `GET /speed/history?suite=0` has the last 50 runs of a suite, oldest first, with the typical time of each request. `change` is there where
   it clearly became faster or slower than in the last run before it that wasn't disturbed. Releases and development builds come apart (`optimized`).

5. `PUT /speed/plans/0` with `{"every": "night", "times": 30}` lets a suite run by itself, each night or each `week`, between 1 and 6 while
   nothing else goes on. Such a run has `planned`, and one that was disturbed isn't kept. `DELETE` ends that.

It asks inside the server, so the network and the browser aren't in it. For pages, look at Measured.

For a stopped-server restore rehearsal with synthetic data, see the [backup and restore guide](backup-restore.md).

## Focused checks

- Rust example — `cargo test -p alcova the_index_agrees_with_sql_for_two_people`.
- Filters — `cargo test -p alcova agree` compares thousands of made-up filters with plain SQL, for two people, on scenes
  and moments. A new field needs three things in `server/src/tests.rs`: how it reads in SQL in `sql`, a chance to be drawn
  in `filter`, and values in `uneven` that are missing, nearly fit and sit on an edge. Then break its comparison in
  `index.rs` once and see the test fail. How long filters take in 24,000 scenes:
  `CARGO_PROFILE_TEST_OPT_LEVEL=3 cargo test -p alcova how_long_filters_take -- --ignored --nocapture`.
- In `server/web`, run `npm run check` for component types or `npx vitest run src/lib/filter.test.ts`
  for a single test file. Choose the file for the behavior you changed.
- For browser tests, rebuild the embedded web app and binary with the build command above after changes.
  From `server/web`, set `ALCOVA` to that binary and select one affected project and test title.
  Keep the `fresh` dependency. It creates the signed-in fixture. Do not pass `--no-deps`.

### Local WebKit on Linux

The iPhone and tablet projects use WebKit. If it reports missing `libevent`, `libmanette` or `libhidapi`,
check for the existing Alcova browser cache before reinstalling anything. In `server/web` run:

```sh
if [ -d "$HOME/.cache/alcova-playwright" ]; then
  export PLAYWRIGHT_BROWSERS_PATH="$HOME/.cache/alcova-playwright"
fi
ALCOVA=../../target/release/alcova npx playwright test --project=iphone -g 'saved filters'
```

This cache is optional and tied to the installed Playwright revisions. If absent or stale, use the standard
setup above with the variable unset. The WebKit launcher sets its own library path. Point Playwright at the
complete browser bundle. A missing shared library is a setup failure, so fix it before retrying browser tests.

## Releases

release-please keeps a pull request open with the next version and its changes. It isn't checked by itself. Before merging it, try every system:
`gh workflow run check.yml --ref release-please--branches--main--components--alcova`. Merging makes the release
with the programs for Linux (Intel/AMD and arm64), Windows and Mac (Apple chips) and the image, as `mrx31415/alcova` on Docker Hub and `ghcr.io/mrx-31415/alcova`. All of them have ffmpeg inside,
built by `scripts/ffmpeg.sh`. `docker build -t alcova:try . && scripts/image-check.sh alcova:try` does the same here.
The apps are signed with a key of its own, which GitHub keeps in the environment `android`, open to `main` only. `android/certificate.sha256` says which key it is, and
the release stops if another was used. `gh workflow run android.yml` on `main` tries it without a release. Builds from anywhere else are signed as trials, and Android doesn't replace one with the other. `-Preleases=URL` makes a build that looks for updates elsewhere.
`scripts/try.py PROGRAM` tries a program on any system, and `scripts/try-worker.py PROGRAM` as a worker machine. Windows, Mac and arm64 are only built and tried for a release: to do it
for a branch, `gh workflow run check.yml --ref BRANCH`, with `-f only=mac` for one of them.
While the repository is private, minutes are limited, and Windows counts twice and Mac ten times.
