# Working on Alcova

Codex and Claude Code share this file. Keep it current in the same PR as any change to these rules.
Work in `server/` (Rust, SQLite) and `server/web/` (Svelte). The root apps, SDK and extension are prototypes.
Add a migration instead of editing released ones. Follow `experiments/10-look/` for new screens.
Use `server/fixtures/` and its fake services. Never query real services in tests.
See [development notes](docs/development.md) for the file map, commands, WebKit setup and releases.

## One issue per thread

- Check branch and working tree, preserve local work, update `main` with `git pull --ff-only` and branch from it.
- Read the issue and inspect the affected flow, callers and tests in batches. Start with `rg -n` and short
  excerpts around matches. Keep output near 1,000 tokens per inspection and expand only for missing context.
  Avoid rereading supplied instructions, generated files, full logs and unchanged diffs.
- Make one coherent edit per behavior. For straightforward Sol tasks start at low effort when selecting a model.
  Escalate only for an unresolved problem. Keep related small changes together.
- Run the narrowest relevant check locally. For UI work preview with `scripts/dev.py` on synthetic data and
  run a focused browser case. For docs check links and examples. GitHub Actions runs the full `scripts/check.sh`
  on each PR. Run it locally only when requested, when testing the checks themselves, when CI is unavailable
  or to reproduce a failure that a focused run cannot isolate.
- For long jobs capture output once, preserve exit status and wait for completion in one blocking call where
  possible. If the tool yields, resume the same wait with the longest practical timeout. Avoid separate log
  polls. Read the failure and its immediate context before retrying. Report pending CI honestly.

## Keep issues true

An issue says what is left, so that the next one to read it can trust it.

- Something bigger than a small fix has an issue before work starts. Look for an open one first.
- A PR says `Closes #N` only when everything under "Done when" is met. Otherwise it says `Part of #N`, and the issue gets
  a comment with what is in and what is left.
- When a plan changes, change the issue's text. What is put off becomes an issue of its own, not a line in a merged PR.
- A design PR that was built in another PR is closed with a link to it.
- `docs/roadmap.md` gives the direction. Change it in the same PR when that changes.

## Test requirements
- **Coverage only goes up.** `scripts/coverage-floor` is the least share of the server's lines that tests must reach; raise it
  when it grows. Web coverage keeps its aggregate floors and requires 100% in each of `lib/filter.ts`,
  `lib/format.ts`, `lib/listed.ts`, `lib/arrows.ts`, `lib/toml.ts`, `lib/conditions.ts`, `lib/custom.ts`, `lib/own.ts` and
  `lib/settings.ts`.
- **Every request** is in `CALLS` in `server/src/tests.rs`. That list checks that strangers get nothing, and that nobody sees
  anything from a library that isn't theirs.
- **The API description is generated.** After changing a request or type:
  `cargo run -q -p alcova -- openapi > docs/v1/openapi.json && (cd server/web && npm run types)`.
- **Filters** are compared with plain SQL written separately. A new field goes in both.
- **Every kind of client** runs `e2e/app.spec.ts`: Chromium and Firefox on a desktop, an Android phone, an iPhone and an iPad
  (WebKit), and a TV with only arrow keys. A new screen gets a test there, and has to fit without scrolling sideways.
  Any error in the page, or request to another site, fails the test.

## Product rules
- The media library and Stash's folders are only ever read. The one exception is `server/src/trash.rs`, for administrators and
  off until one turns it on: it moves files that can go to a trash folder, and deletes them only when someone empties that.
  Nothing else may write there. It never takes the last file of a scene, except one that can't be read, which it tries once more
  just before. Nothing is sent to other sites unless the person asked for it.
  Adding a key is asking that database; the one exception is the icons of linked sites, which the server loads once
  unless the setting `link_icons` is off. Tests never ask other sites: the made-up library turns that off.
- What someone can't see doesn't exist: 404, and no count includes it. `my.` fields always mean the person asking.
- Nothing blinks: old results stay until the new ones are here.
- A video that crashes ffmpeg only ends the helper process. Keep anything that opens a file with ffmpeg in there, except playing.
- A scan deletes nothing. What is gone is marked, and an empty or unreachable folder counts as a disk that is off.
- Styles are shared by the whole web app: look for a class name in `src/*.css` before giving it a new meaning.
- Lists answer in a few milliseconds with 25,000 scenes. Measure with `scripts/speed.py` when touching `index.rs`,
  `scenes.rs` or `scan.rs`, and update the table in the README when a release changes it.
- It has to keep working on Windows, Mac and Linux, and on arm64. What only one system has gets a place of its own.
- Background work says what it did and how long it took: a job's steps go through `work::step`, and every question to
  a database is logged with its time. The log is kept in memory and shown under Settings, Log.
- A new setting gets a line in `server/web/src/lib/settings.ts`, with other words people use for it, and `id="s-…"` on its row,
  so it can be found. Tests notice a line without its row, not a setting without a line.
- Text in the interface is plain and short. Comments say why, not what.
- **Never commit anything from a real library:** no names, titles, pictures, paths, addresses or keys, also not in commit
  messages, issues or pull requests. Keep agent session links out of commits and PRs. `data/` is ignored for that reason.

## Pull requests

Open a PR after focused checks. Its title becomes the commit and determines the version.
Use `feat:` for new behavior, `fix:` for repairs, or `docs:`, `refactor:`, `test:`, `perf:`, `build:`, `ci:`, `chore:`.
Add `!` before the colon for breaking changes. Eligible PRs **merge automatically** after checks pass.
Use a draft or the `hold` label to prevent merging.
A draft gets a quick check with one browser; marking it ready runs every kind of client. One full check fills nearly all
of GitHub's machines, so push when a change is finished, not after every small repair, and put small changes to the same
screen in one PR. Follow the [release checks](docs/development.md#releases)
before merging a release.
