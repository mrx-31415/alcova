# Alcova product roadmap

As of 29 December 2026, after 0.3.0. This is a sequence of outcomes, not a release commitment.
[Decisions](decisions.md) still govern scope. Check the [implemented API](v1/openapi.json) before relying on
[planned endpoints](v1/api.md). Work in `server/`. The root apps, SDK and extension are [prototype evidence](prototype.md).

## Product direction

Make a local library easy to browse, play and repair before taking responsibility for another application's data.
Someone moving from Stash should be able to verify what came across, recover from mistakes and keep using Stash
while evaluating Alcova. The way in is a connection: connect to Stash for a complete first copy ([H8](https://github.com/mrx-31415/alcova/issues/86)),
keep the two in sync while both are in use ([H9](https://github.com/mrx-31415/alcova/issues/87)), send changes made in Alcova back (decided in [H7](https://github.com/mrx-31415/alcova/issues/23), built in [H11](https://github.com/mrx-31415/alcova/issues/120)), and move
for good when ready ([H10](https://github.com/mrx-31415/alcova/issues/88)). Sending back starts off and begins with a dry run. When both sides changed the
same field, nothing is overwritten: the person chooses. Nothing writes to Stash until sending is turned on.

| Order | What a user should be able to do | How far |
|---|---|---|
| Done | Browse, filter, play and repair a library, copy it from Stash and keep both in sync, and add plugins such as Auto Seek | In 0.3.0 |
| Now | Find details from the page itself, see which files can't be read, leave Stash for good, and run plugins on a Windows or Mac computer | The first two have issues. Leaving is being tried. Workers for Windows and Mac are in beta |
| Next | Get recommendations as in Curator, with matchups and Expand | The places for plugins are there. A new server now walks you through setting it up |
| Later | Find scenes by a picture, use dedicated phone and TV apps, and install plugins by others | Search by picture works for programs, without a page. Others' plugins wait for confinement |

Performance and release quality apply throughout. Start measurements before changing loading or card layout.
Do not block unrelated work on an experiment. A negative result with measurements closes the experiment.

## Next, in order

1. **Two small fixes.** A closed notice stays closed on every device ([G11](https://github.com/mrx-31415/alcova/issues/326)). Only files that can't be read count as such, and
   Health says what is wrong with each ([G12](https://github.com/mrx-31415/alcova/issues/327)).
2. **[G14](https://github.com/mrx-31415/alcova/issues/329) Find details from the page of a scene or performer.** Shows what differs, to take field by field, cover and photo
   included. Tags follow ([G15](https://github.com/mrx-31415/alcova/issues/330)).
3. **[H10](https://github.com/mrx-31415/alcova/issues/88) Move for good from Stash.** Copies the previews Alcova still shows from Stash's folder, then ends the
   connection. The one-step move during setup, from Stash's database file, is a part of its own.
4. **Workers on Windows and Mac**, the rest of [X15](https://github.com/mrx-31415/alcova/issues/123). Try it on a real Windows computer. A second setup line on one
   computer silently replaces the first worker, and should warn.
5. **Curator as a plugin**, from the trial in [X4](https://github.com/mrx-31415/alcova/issues/40): recommendation lanes, then matchups, Expand and insights.
   One plugin at a time. Interactive pages by plugins are being designed first.
6. **[H3](https://github.com/mrx-31415/alcova/issues/19) Guided setup** is there: account, folders or Stash, details, files, Auto Seek, look and a tour. See how it does for
   someone new.
7. **A page to search by picture.** The [index and its API](v1/visual-index.md) are there. Decide what the page is for first.

## Open issues

What is left of each, not what it once planned. Nothing here is promised.

| Issue | What is left |
|---|---|
| **Stash and setup** | |
| [H10](https://github.com/mrx-31415/alcova/issues/88) | See above |
| [H3](https://github.com/mrx-31415/alcova/issues/19) | See above |
| [H5](https://github.com/mrx-31415/alcova/issues/21) | An opt-in notice of new versions |
| [F15](https://github.com/mrx-31415/alcova/issues/60) | More of Stash's saved filters come along, now that Alcova can ask most of them |
| **Details and repair** | |
| [G11](https://github.com/mrx-31415/alcova/issues/326), [G12](https://github.com/mrx-31415/alcova/issues/327) | See above |
| [G13](https://github.com/mrx-31415/alcova/issues/328) | Files that can't be read go to the trash, after another check that says what is wrong. Waits for G12. Unlike with duplicates, it may be a scene's only file |
| [G14](https://github.com/mrx-31415/alcova/issues/329), [G15](https://github.com/mrx-31415/alcova/issues/330) | See above. G15 waits for G14 |
| [G16](https://github.com/mrx-31415/alcova/issues/331) | Shift-click and "Some…" for performers, as scenes have |
| **Filters and speed** | |
| [F19](https://github.com/mrx-31415/alcova/issues/332) | Filter scenes by the size of their cover, and performers by that of their photo |
| [F13](https://github.com/mrx-31415/alcova/issues/58) | Filtering on waiting matches and failed lookups is in ([#186](https://github.com/mrx-31415/alcova/pull/186)). Compare with the issue and close, or say what is missing |
| [F14](https://github.com/mrx-31415/alcova/issues/59) | Time watched and stopped part-way are in ([#183](https://github.com/mrx-31415/alcova/pull/183)). The same |
| [F16](https://github.com/mrx-31415/alcova/issues/61) | Whether patterns such as regular expressions are worth it |
| [F17](https://github.com/mrx-31415/alcova/issues/62) | Random combinations are compared with SQL ([#180](https://github.com/mrx-31415/alcova/pull/180)). Timings are run by hand |
| [P2](https://github.com/mrx-31415/alcova/issues/25) | Pages load when a link is pressed ([#97](https://github.com/mrx-31415/alcova/pull/97)). Whether loading earlier helps isn't measured |
| [P6](https://github.com/mrx-31415/alcova/issues/106) | The report of where time goes is in ([#198](https://github.com/mrx-31415/alcova/pull/198)). A check that runs by itself is undecided |
| **Playback** | |
| [U5](https://github.com/mrx-31415/alcova/issues/33) | A private way to say a scene was good, besides Os |
| [U6](https://github.com/mrx-31415/alcova/issues/34) | Whether to remember which parts were watched |
| **Plugins and workers** | |
| [X2](https://github.com/mrx-31415/alcova/issues/38) | A walkthrough for someone else who writes a plugin. The parts are described under `v1/plugin-*.md` |
| [X3](https://github.com/mrx-31415/alcova/issues/39) | Installing from named sources and Alcova's own list are in ([#221](https://github.com/mrx-31415/alcova/pull/221), [#242](https://github.com/mrx-31415/alcova/pull/242)). Who may publish, and how a bad one is withdrawn, is open |
| [X4](https://github.com/mrx-31415/alcova/issues/40) | See above |
| [X7](https://github.com/mrx-31415/alcova/issues/43) | Whether point-and-click scrapers are worth it, now with the browser extension connected to Alcova |
| [X13](https://github.com/mrx-31415/alcova/issues/121), [X14](https://github.com/mrx-31415/alcova/issues/122) | One-line setup, delivery of plugins and updates work on Linux. [Workers](v1/workers.md) says what is left of each stage |
| [X15](https://github.com/mrx-31415/alcova/issues/123) | Confinement, memory caps, and trying the beta for Windows and Mac. Starting with the computer (Linux) and waking are in |
| [X16](https://github.com/mrx-31415/alcova/issues/335) | A plugin that can't start keeps its work waiting and says why, instead of failing all of it |
| **Clients and reviewing** | |
| [X8](https://github.com/mrx-31415/alcova/issues/44), [X9](https://github.com/mrx-31415/alcova/issues/45) | Phone and TV apps. The web app has to fall short of something specific first |
| [E1](https://github.com/mrx-31415/alcova/issues/84) | What to look for at each stop of the review tour |
| [X6](https://github.com/mrx-31415/alcova/issues/42) | Parked: release discovery |

## Done

Built or decided since the first plan. Issues marked * are still open on GitHub and can be closed.

| Area | Issues |
|---|---|
| First packages | [A](https://github.com/mrx-31415/alcova/issues/1), [B](https://github.com/mrx-31415/alcova/issues/2), [C](https://github.com/mrx-31415/alcova/issues/3), [D](https://github.com/mrx-31415/alcova/issues/4), [E](https://github.com/mrx-31415/alcova/issues/5), [F](https://github.com/mrx-31415/alcova/issues/6) |
| Filters | [F1](https://github.com/mrx-31415/alcova/issues/46), [F2](https://github.com/mrx-31415/alcova/issues/47), [F3](https://github.com/mrx-31415/alcova/issues/48)\* ([#161](https://github.com/mrx-31415/alcova/pull/161)), [F4](https://github.com/mrx-31415/alcova/issues/49), [F5](https://github.com/mrx-31415/alcova/issues/50)\* ([#155](https://github.com/mrx-31415/alcova/pull/155)), [F6](https://github.com/mrx-31415/alcova/issues/51), [F7](https://github.com/mrx-31415/alcova/issues/52)\* ([#157](https://github.com/mrx-31415/alcova/pull/157)), [F8](https://github.com/mrx-31415/alcova/issues/53)\* ([#200](https://github.com/mrx-31415/alcova/pull/200)), [F9](https://github.com/mrx-31415/alcova/issues/54)\* ([#150](https://github.com/mrx-31415/alcova/pull/150)), [F10](https://github.com/mrx-31415/alcova/issues/55)\* ([#153](https://github.com/mrx-31415/alcova/pull/153)), [F11](https://github.com/mrx-31415/alcova/issues/56)\* ([#192](https://github.com/mrx-31415/alcova/pull/192)), [F12](https://github.com/mrx-31415/alcova/issues/57)\* ([#193](https://github.com/mrx-31415/alcova/pull/193)), [F18](https://github.com/mrx-31415/alcova/issues/63)\* ([#156](https://github.com/mrx-31415/alcova/pull/156)) |
| Finding and reviewing | [G1](https://github.com/mrx-31415/alcova/issues/7)\* ([#69](https://github.com/mrx-31415/alcova/pull/69)), [G2](https://github.com/mrx-31415/alcova/issues/8)\* ([#195](https://github.com/mrx-31415/alcova/pull/195)), [G3](https://github.com/mrx-31415/alcova/issues/9)\* ([#170](https://github.com/mrx-31415/alcova/pull/170)), [G4](https://github.com/mrx-31415/alcova/issues/10)\* ([#154](https://github.com/mrx-31415/alcova/pull/154)), [G5](https://github.com/mrx-31415/alcova/issues/11)\* ([#149](https://github.com/mrx-31415/alcova/pull/149)), [G6](https://github.com/mrx-31415/alcova/issues/12)\* (one panel, [#200](https://github.com/mrx-31415/alcova/pull/200)), [G7](https://github.com/mrx-31415/alcova/issues/13), [G8](https://github.com/mrx-31415/alcova/issues/14), [G9](https://github.com/mrx-31415/alcova/issues/15), [G10](https://github.com/mrx-31415/alcova/issues/16)\* ([#71](https://github.com/mrx-31415/alcova/pull/71)) |
| Stash, setup and recovery | [H1](https://github.com/mrx-31415/alcova/issues/17), [H2](https://github.com/mrx-31415/alcova/issues/18), [H4](https://github.com/mrx-31415/alcova/issues/20)\* ([#194](https://github.com/mrx-31415/alcova/pull/194)), [H6](https://github.com/mrx-31415/alcova/issues/22)\* ([#256](https://github.com/mrx-31415/alcova/pull/256)), [H7](https://github.com/mrx-31415/alcova/issues/23), [H8](https://github.com/mrx-31415/alcova/issues/86), [H9](https://github.com/mrx-31415/alcova/issues/87), [H11](https://github.com/mrx-31415/alcova/issues/120)\* ([#125](https://github.com/mrx-31415/alcova/pull/125)) |
| Speed and layout | [P1](https://github.com/mrx-31415/alcova/issues/24), [P3](https://github.com/mrx-31415/alcova/issues/26)\* ([#97](https://github.com/mrx-31415/alcova/pull/97), [#145](https://github.com/mrx-31415/alcova/pull/145)), [P4](https://github.com/mrx-31415/alcova/issues/27)\* ([#134](https://github.com/mrx-31415/alcova/pull/134)), [P5](https://github.com/mrx-31415/alcova/issues/28)\* ([#136](https://github.com/mrx-31415/alcova/pull/136)) |
| Playback and look | [U1](https://github.com/mrx-31415/alcova/issues/29)\* ([#151](https://github.com/mrx-31415/alcova/pull/151)), [U2](https://github.com/mrx-31415/alcova/issues/30)\* (the wheel and the full frame, [#207](https://github.com/mrx-31415/alcova/pull/207), [#211](https://github.com/mrx-31415/alcova/pull/211)), [U3](https://github.com/mrx-31415/alcova/issues/31), [U4](https://github.com/mrx-31415/alcova/issues/32), [U7](https://github.com/mrx-31415/alcova/issues/35)\* ([#130](https://github.com/mrx-31415/alcova/pull/130)), [U8](https://github.com/mrx-31415/alcova/issues/36)\* ([#132](https://github.com/mrx-31415/alcova/pull/132)) |
| Plugins | [X1](https://github.com/mrx-31415/alcova/issues/37), [X5](https://github.com/mrx-31415/alcova/issues/41)\* ([#109](https://github.com/mrx-31415/alcova/pull/109)), [X10](https://github.com/mrx-31415/alcova/issues/99)\* ([#112](https://github.com/mrx-31415/alcova/pull/112)), [X11](https://github.com/mrx-31415/alcova/issues/100)\* ([#114](https://github.com/mrx-31415/alcova/pull/114)), [X12](https://github.com/mrx-31415/alcova/issues/101)\* ([#119](https://github.com/mrx-31415/alcova/pull/119)) |

Also built, without an issue in the first plan: collections, duplicates and a trash folder, captions, custom fields, choosing
card layouts and shared themes, moments set with a wheel, plugins with pages and timelines of their own, worker machines, and
the visual index. The [changelog](../CHANGELOG.md) has all of it.

## How the issues are written

Each issue starts with what changes for the person using Alcova, when it is done, how to review it on the test
address and what is out of scope. Technical pointers for the agent come last. Labels give the type, the status
(`status: ready`, `waiting`, `in progress`, `parked`), the area and `next` for what to take first. The labels are older than
this page: where they differ, this page is right.

## What still holds from the first plan

- Do not start a second importer. Everything from Stash goes through the mapping and comparison of the move.
- Plugins run as supervised processes, and that alone cannot confine access to files or the network. Only Alcova's own
  plugins are listed, and public installation waits for confinement.
- A backup is only as good as a tested restore of the whole data directory. See [backup and restore](backup-restore.md).
- Keep outbound requests opt-in. No library data, screenshots from real libraries or secrets in reports.
- Measure before preloading: opening every visible video could take the streams and bandwidth someone wants to watch with.
- `scripts/check.sh` runs before an automatic merge. A green merge does not prevent a manual bypass.

## How to take one package

Use one ID per branch from updated main. Read [AGENTS.md](../AGENTS.md). In the issues, web files live under
`server/web/src/` and Rust files under `server/src/`. Open the linked issue for the implementation approach and completion checks. A dependency means
wait for its result, including a decision to proceed. Otherwise work can start independently. Serialize edits to
the same view, saved filter format or migration number. Keep experiments out of production until accepted.

Use invented fixtures and local fakes. Run focused local checks and leave the full suite to PR CI for ordinary changes.
Follow the repository checks for code, including client tests for UI changes,
access isolation and generated types for API changes, SQL parity and speed measurements for index changes.
For documentation, verify links and walk the described flow. Each experiment ends with a reproducible procedure,
observations, a recommendation and what would reverse it in [findings](findings.md).

## Choosing an agent

Each issue suggests a model for Codex and one for Claude. Pick **one**, with the starting effort listed for it.
These are cost-conscious starting recommendations based on the scoped task. They do not change runner settings.
The options serve similar roles. Their token use, effort scales and subscription limits differ.

- For straightforward Sol tasks start at low. Use medium for broader changes and for Claude Sonnet 5.5.
- Use GPT-6.1 Terra or Claude Sonnet 5.5 for visual comparisons with fixture screenshots.
- Use GPT-6.3 Astra or Claude Opus 5.5 where nested queries, visibility across linked files or isolation
  between processes come together with several ways to fail, such as confining workers.

Start with the issue and the named files. If a concrete counterexample still fails after a focused fix,
or two interpretations of a permission boundary remain plausible, isolate that question and try high effort
on it alone. Keep the failing fixture and relevant diff. No package requires xhigh up front.
A missing product decision or unavailable test device cannot be resolved by increasing effort.

In [Claude Code](https://code.claude.com/docs/en/model-config), select the available Sonnet or Opus model
with `/model` and set `/effort medium`.

**Build** ends with tested behavior. **Document** ends with verified instructions or a coverage matrix.
**Diagnose** may end with a reliable reproduction and no patch. **Experiment** ends with evidence and a recommendation.
**Decision** produces options and consequences for the maintainer. **Gated** also needs a product or branch decision.
Only Build and an explicitly released Gated package authorize planned product changes. Keep fixes from Diagnose confined to a reproduced defect.

## Decisions reserved for the maintainer

- Select a plugin trust model before others' plugins are listed.
- Say what a page to search by picture is for.
- Decide on keeping watched parts (U6) separately, and on a speed check that runs by itself (P6).
- Decide on native client ownership after the device trials.
- Choose an enforceable merge policy or accept documented manual checks.
