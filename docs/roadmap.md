# Alcova product roadmap

Proposed against main at `75f87dd`, 19 December 2026. This is a sequence of outcomes, not a release commitment.
[Decisions](decisions.md) still govern scope. Check the [implemented API](v1/openapi.json) before relying on
[planned endpoints](v1/api.md). Work in `server/`. The root apps, SDK and extension are [prototype evidence](prototype.md).

## Product direction

Make a local library easy to browse, play and repair before taking responsibility for another application's data.
Someone moving from Stash should be able to verify what came across, recover from mistakes and keep using Stash
while evaluating Alcova. The way in is a connection: connect to Stash for a complete first copy ([H8](https://github.com/mrx-31415/alcova/issues/86)),
keep the two in sync while both are in use ([H9](https://github.com/mrx-31415/alcova/issues/87)), send changes made in Alcova back (decided in [H7](https://github.com/mrx-31415/alcova/issues/23), built in [H11](https://github.com/mrx-31415/alcova/issues/120)), and move
for good when ready ([H10](https://github.com/mrx-31415/alcova/issues/88)). Sending back starts off and begins with a dry run. When both sides changed the
same field, nothing is overwritten: the person chooses. Nothing writes to Stash until sending is turned on.

| Order | What a user should be able to do | Evidence to advance |
|---|---|---|
| Now | Open a scene quietly, reverse a list, understand tag controls and review the product repeatably | A–F below pass independently. Record real gaps from the tour and filter inventory. |
| Next | Diagnose library problems with combined filters, resolve uncertain matches, understand work in progress and get through setup | On fixtures, a new user can import or scan, distinguish failure from no match, correct a scene and recover a copy. |
| Then | Use a phone comfortably, mark a moment quickly and adjust appearance | Touch and remote checks pass. Compare speed, readability and data use against today's UI. |
| Later | Extend Alcova and use dedicated clients | A confined example survives failure tests. Each external integration and native client has a specific advantage and owner. |

Performance and release quality apply throughout. Start measurements before changing loading or card layout.
Do not block unrelated work on an experiment. A negative result with measurements closes the experiment.

## Progress

Done on main as of 20 December 2026. The tables below keep the original plan, so check here before starting a package.

| Package | Merged in |
|---|---|
| [A](https://github.com/mrx-31415/alcova/issues/1) | [`815c423`](https://github.com/mrx-31415/alcova/commit/815c423) |
| [B](https://github.com/mrx-31415/alcova/issues/2) | [`9959845`](https://github.com/mrx-31415/alcova/commit/9959845) |
| [C](https://github.com/mrx-31415/alcova/issues/3) | [`63a95b7`](https://github.com/mrx-31415/alcova/commit/63a95b7) |
| [D](https://github.com/mrx-31415/alcova/issues/4) | [`633c3fc`](https://github.com/mrx-31415/alcova/commit/633c3fc) |
| [E](https://github.com/mrx-31415/alcova/issues/5) | [`4be1ddd`](https://github.com/mrx-31415/alcova/commit/4be1ddd) |
| [F](https://github.com/mrx-31415/alcova/issues/6) | [`43c9875`](https://github.com/mrx-31415/alcova/commit/43c9875) |
| [F1](https://github.com/mrx-31415/alcova/issues/46) | [`c1d39c0`](https://github.com/mrx-31415/alcova/commit/c1d39c0) |
| [H1](https://github.com/mrx-31415/alcova/issues/17) | [`1d2dc48`](https://github.com/mrx-31415/alcova/commit/1d2dc48) |
| [H2](https://github.com/mrx-31415/alcova/issues/18) | [`cb7b99b`](https://github.com/mrx-31415/alcova/commit/cb7b99b) |
| [U3](https://github.com/mrx-31415/alcova/issues/31) | [`b592670`](https://github.com/mrx-31415/alcova/commit/b592670) |

## How the issues are written

Each issue starts with what changes for the person using Alcova, when it is done, how to review it on the test
address and what is out of scope. Technical pointers for the agent come last. Labels give the type, the status
(`status: ready`, `waiting`, `in progress`, `parked`), the area and `next` for what to take first. Filtering is the
current priority, starting with [F2](https://github.com/mrx-31415/alcova/issues/47).

## Where to start

Start A and B for immediate playback and browsing improvements. Start F and F1 independently. The [filter plan](filtering.md) explains the diagnostic workflow.
C needs a production-build reproduction. D can proceed independently. Start H1, H2 and P1 early if recovery,
migration or speed work is next. The order in the tables expresses product priority. The After column lists
technical prerequisites. An empty dependency list alone does not promote later work into the first batch.

| If the question is… | Start here | Defer until there is evidence |
|---|---|---|
| Can Alcova replace Stash? | H1 restore, H2 fidelity, H8 complete copy, H3 setup | H7 sending back waits for H9 sync; neither can make up for an incomplete copy. |
| Why does browsing feel slow? | P1 timings, P3 Back navigation | P2 prefetch may compete with the stream a user actually wants. |
| What should all filters share? | F inventory, F1 contract, F2 editor, G5 common controls | Identical field lists would conflate people, scenes and moments. |
| What belongs in core? | Keep access, playback, review, undo and rendering in core. Trial replaceable ranking in X4 and heavy detection in X5. | X6 is parked until plugins ship. Appreciation (U5) and watched parts (U6) exist to feed recommendations, but stay opt-in and never required. |
| How can agents work consistently? | Use the root instructions, E for review and X2 for plugin-specific guidance. | Add local instructions only for a distinct build, test or permission boundary. |

## Findings that change the plan

- The app already routes by hash and listens for changes in `lib/state.svelte.ts`. Check remounts, repeated requests,
  image decoding and playback startup independently. Opening every visible video could consume streams and bandwidth.
- `New.svelte` separates choices and empty results and offers other search words. `Editor.svelte` supports manual edits.
  `Run.svelte` sends uncertain results to individual scenes. Test the handoff from bulk runs before adding another inbox.
- `Work.svelte` already refreshes on work events. Aim for useful progress where totals are known and honest states elsewhere.
- Main has saved filters and a Stash migration. The draft [Stash import wizard](https://github.com/mrx-31415/alcova/pull/77) includes
  folder mapping, import counts and progress, but copies far less than the migration and runs in one request.
  H8 turns it into the connection's first copy, sharing the migration's mapping. Do not start a parallel importer.
- The CI workflow already runs `scripts/check.sh` before automatic merge. The server line floor is 97%.
  The web configuration requires 100% of each of filter, format, arrows and TOML, as the root instructions say (D). Neither coverage nor a green automatic merge prevents manual bypass.
- Releases already publish an image to GHCR. Docker Hub is a distribution choice. A version notice can work in a
  container, but the operator still needs to replace the image. Keep outbound requests opt-in.
- The agreed plugin model is WIT components plus supervised processes for heavy work. The experiment is not a shipped
  runtime. Native process supervision alone cannot confine access to files or the network. Public installation waits.
- Backups are in v1 scope. A database copy helper does not establish a tested restore of the whole data directory.
  Prove recovery before encouraging bulk cleanup. No library data, screenshots from real libraries or secrets in reports.

## How to take one package

Use one ID per branch from updated main. Read [AGENTS.md](../AGENTS.md). In the tables, web files live under
`server/web/src/` and Rust files under `server/src/`. Open the linked issue for the implementation approach and completion checks. A dependency means
wait for its result, including a decision to proceed. Otherwise work can start independently. Serialize edits to
the same view, saved filter format or migration number. Keep experiments out of production until accepted.

Use invented fixtures and local fakes. Run focused local checks and leave the full suite to PR CI for ordinary changes.
Follow the repository checks for code, including client tests for UI changes,
access isolation and generated types for API changes, SQL parity and speed measurements for index changes.
For documentation, verify links and walk the described flow. Each experiment ends with a reproducible procedure,
observations, a recommendation and what would reverse it in [findings](findings.md).

## Choosing an agent

Pick **one** of the two models in each row. Use the starting effort listed for that platform.
These are cost-conscious starting recommendations based on the scoped task. They do not change runner settings.
The options serve similar roles. Their token use, effort scales and subscription limits differ.

- For straightforward Sol tasks start at low. Use medium for broader changes and for Claude Sonnet 5.5.
- Use GPT-6.1 Terra or Claude Sonnet 5.5 for visual comparisons with fixture screenshots.
- Use GPT-6.3 Astra or Claude Opus 5.5 for F3, F6 and X1. These combine nested query preservation,
  visibility across linked files or isolation across calls with multiple failure modes.

Start with the issue and the named files. If a concrete counterexample still fails after a focused fix,
or two interpretations of a permission boundary remain plausible, isolate that question and try high effort
on it alone. Keep the failing fixture and relevant diff. No package requires xhigh up front.
A missing product decision or unavailable test device cannot be resolved by increasing effort.

In [Claude Code](https://code.claude.com/docs/en/model-config), select the available Sonnet or Opus model
with `/model` and set `/effort medium`. The table names the preferred versions when available.

**Build** ends with tested behavior. **Document** ends with verified instructions or a coverage matrix.
**Diagnose** may end with a reliable reproduction and no patch. **Experiment** ends with evidence and a recommendation.
**Decision** produces options and consequences for the maintainer. **Gated** also needs a product or branch decision.
A row without a dependency can start its stated deliverable. Only Build and an explicitly released Gated package
authorize planned product changes. Keep fixes from Diagnose confined to a reproduced defect.

## First independent packages

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [A](https://github.com/mrx-31415/alcova/issues/1) | Make scene autoplay an opt-in device setting | Build | — | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [B](https://github.com/mrx-31415/alcova/issues/2) | Let people reverse scene and moment sort order | Build | — | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [C](https://github.com/mrx-31415/alcova/issues/3) | Diagnose diamond-shaped tag tree controls | Diagnose | — | `gpt-6.1-terra` | medium | Sonnet 5.5 | medium |
| [D](https://github.com/mrx-31415/alcova/issues/4) | Reconcile coverage policy with the merge checks | Build | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [E](https://github.com/mrx-31415/alcova/issues/5) | Build a repeatable maintainer tour using fixtures | Document | — | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [F](https://github.com/mrx-31415/alcova/issues/6) | Map Stash filter semantics and Alcova diagnostic coverage | Document | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |

## Filtering for investigation

Start with the [diagnostic scenarios, Stash comparison and query rules](filtering.md).
F maps capabilities. F1 tests the existing contract. F2 makes working fields discoverable and F3 supports
composition. After that, choose field families by the investigation they unblock. G3 and G4 are the first
path and codec slices. They share the advanced editor. Avoid parallel edits to the same query or index code.

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [F1](https://github.com/mrx-31415/alcova/issues/46) | Make the advertised filter operators executable | Build | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F2](https://github.com/mrx-31415/alcova/issues/47) | Build a searchable advanced condition editor for Scenes and Moments | Build | [F1](https://github.com/mrx-31415/alcova/issues/46) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F3](https://github.com/mrx-31415/alcova/issues/48) | Edit nested all, any and not groups without losing saved queries | Build | [F2](https://github.com/mrx-31415/alcova/issues/47) | `gpt-6.3-astra` | medium | Opus 5.5 | medium |
| [F4](https://github.com/mrx-31415/alcova/issues/49) | Inspect why a saved diagnostic filter returns no matches | Build | [F3](https://github.com/mrx-31415/alcova/issues/48) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F5](https://github.com/mrx-31415/alcova/issues/50) | Filter on played-file media properties | Build | [G4](https://github.com/mrx-31415/alcova/issues/10) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F6](https://github.com/mrx-31415/alcova/issues/51) | Match multiple conditions against the same linked file | Build | [F3](https://github.com/mrx-31415/alcova/issues/48), [F5](https://github.com/mrx-31415/alcova/issues/50) | `gpt-6.3-astra` | medium | Opus 5.5 | medium |
| [F7](https://github.com/mrx-31415/alcova/issues/52) | Query scene metadata gaps and relationship counts | Build | [F2](https://github.com/mrx-31415/alcova/issues/47) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F8](https://github.com/mrx-31415/alcova/issues/53) | Extend same-performer filtering across scene and moment searches | Build | [F3](https://github.com/mrx-31415/alcova/issues/48), [F](https://github.com/mrx-31415/alcova/issues/6) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F9](https://github.com/mrx-31415/alcova/issues/54) | Add diagnostic filters to the Performers page | Build | [F](https://github.com/mrx-31415/alcova/issues/6) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F10](https://github.com/mrx-31415/alcova/issues/55) | Filter tags by hierarchy, aliases and usage ranges | Build | [F](https://github.com/mrx-31415/alcova/issues/6) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F11](https://github.com/mrx-31415/alcova/issues/56) | Separate moment criteria from parent scene criteria | Build | [F3](https://github.com/mrx-31415/alcova/issues/48) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F12](https://github.com/mrx-31415/alcova/issues/57) | Find missing fingerprints and exact duplicate media | Build | [F6](https://github.com/mrx-31415/alcova/issues/51) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F13](https://github.com/mrx-31415/alcova/issues/58) | Find scenes with unresolved metadata and missing provider links | Build | [F2](https://github.com/mrx-31415/alcova/issues/47) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F14](https://github.com/mrx-31415/alcova/issues/59) | Query private watch and resume diagnostics | Build | [F2](https://github.com/mrx-31415/alcova/issues/47) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F15](https://github.com/mrx-31415/alcova/issues/60) | Expand lossless import of Stash saved diagnostics | Build | [F](https://github.com/mrx-31415/alcova/issues/6), [H2](https://github.com/mrx-31415/alcova/issues/18), [F3](https://github.com/mrx-31415/alcova/issues/48) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F16](https://github.com/mrx-31415/alcova/issues/61) | Evaluate bounded pattern matching for diagnostic searches | Experiment | [F1](https://github.com/mrx-31415/alcova/issues/46), [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F17](https://github.com/mrx-31415/alcova/issues/62) | Verify filter combinations against SQL and browsing budgets | Build | [F3](https://github.com/mrx-31415/alcova/issues/48), [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [F18](https://github.com/mrx-31415/alcova/issues/63) | Assess unsupported Stash entities and custom metadata | Decision | [F](https://github.com/mrx-31415/alcova/issues/6) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |

## Finding and reviewing

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [G1](https://github.com/mrx-31415/alcova/issues/7) | Reverse performer order | Build | [B](https://github.com/mrx-31415/alcova/issues/2) | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [G2](https://github.com/mrx-31415/alcova/issues/8) | Reverse tag order within groups | Build | [G1](https://github.com/mrx-31415/alcova/issues/7) | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [G3](https://github.com/mrx-31415/alcova/issues/9) | Filter scenes and moments by path | Build | [F2](https://github.com/mrx-31415/alcova/issues/47) | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [G4](https://github.com/mrx-31415/alcova/issues/10) | Filter on video codec | Build | [F2](https://github.com/mrx-31415/alcova/issues/47) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [G5](https://github.com/mrx-31415/alcova/issues/11) | Align common filter interactions | Build | [F](https://github.com/mrx-31415/alcova/issues/6) | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [G6](https://github.com/mrx-31415/alcova/issues/12) | Test whether filter controls should move | Experiment | [E](https://github.com/mrx-31415/alcova/issues/5) | `gpt-6.1-terra` | medium | Sonnet 5.5 | medium |
| [G7](https://github.com/mrx-31415/alcova/issues/13) | Decide whether studios need a page | Experiment | [E](https://github.com/mrx-31415/alcova/issues/5) | `gpt-6.1-terra` | medium | Sonnet 5.5 | medium |
| [G8](https://github.com/mrx-31415/alcova/issues/14) | Review unresolved scenes from a bulk lookup | Build | [E](https://github.com/mrx-31415/alcova/issues/5) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [G9](https://github.com/mrx-31415/alcova/issues/15) | Test a Library health grouping | Experiment | [E](https://github.com/mrx-31415/alcova/issues/5) | `gpt-6.1-terra` | medium | Sonnet 5.5 | medium |
| [G10](https://github.com/mrx-31415/alcova/issues/16) | Show progress for active work | Build | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |

## Setup, recovery and release

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [H1](https://github.com/mrx-31415/alcova/issues/17) | Rehearse a complete restore | Document | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H2](https://github.com/mrx-31415/alcova/issues/18) | Audit Stash migration fidelity | Document | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H3](https://github.com/mrx-31415/alcova/issues/19) | Guide first setup through to a usable library | Gated | [H8](https://github.com/mrx-31415/alcova/issues/86) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H4](https://github.com/mrx-31415/alcova/issues/20) | Write the first user guide | Document | [E](https://github.com/mrx-31415/alcova/issues/5) | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [H5](https://github.com/mrx-31415/alcova/issues/21) | Define an opt-in version notice | Experiment | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H6](https://github.com/mrx-31415/alcova/issues/22) | Plan a Docker Hub mirror of release images | Experiment | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H7](https://github.com/mrx-31415/alcova/issues/23) | Send changes back to a connected Stash safely | Decision | [H9](https://github.com/mrx-31415/alcova/issues/87) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H8](https://github.com/mrx-31415/alcova/issues/86) | Connect to Stash with a complete first copy | Build | — | `gpt-6.2-sol` | high | Sonnet 5.5 | high |
| [H9](https://github.com/mrx-31415/alcova/issues/87) | Keep Alcova in sync with a connected Stash | Build | [H8](https://github.com/mrx-31415/alcova/issues/86) | `gpt-6.2-sol` | high | Sonnet 5.5 | high |
| [H10](https://github.com/mrx-31415/alcova/issues/88) | Move for good from Stash | Build | [H8](https://github.com/mrx-31415/alcova/issues/86) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [H11](https://github.com/mrx-31415/alcova/issues/120) | Send changes made in Alcova back to Stash | Build | [H7](https://github.com/mrx-31415/alcova/issues/23), [H9](https://github.com/mrx-31415/alcova/issues/87) | `gpt-6.2-sol` | high | Sonnet 5.5 | high |

## Speed and layout

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [P1](https://github.com/mrx-31415/alcova/issues/24) | Establish a repeatable browsing speed baseline | Experiment | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [P2](https://github.com/mrx-31415/alcova/issues/25) | Measure whether prefetch pays off | Experiment | [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [P3](https://github.com/mrx-31415/alcova/issues/26) | Locate unnecessary rendering on Back | Experiment | [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [P4](https://github.com/mrx-31415/alcova/issues/27) | Compare compact scene cards | Experiment | [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.1-terra` | medium | Sonnet 5.5 | medium |
| [P5](https://github.com/mrx-31415/alcova/issues/28) | Adjust scene card size per device | Build | [P4](https://github.com/mrx-31415/alcova/issues/27) | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [P6](https://github.com/mrx-31415/alcova/issues/106) | Find where the time goes, and notice slowdowns | Experiment | [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |

## Playback and appearance

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [U1](https://github.com/mrx-31415/alcova/issues/29) | Make a single touch toggle playback | Build | [A](https://github.com/mrx-31415/alcova/issues/1) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [U2](https://github.com/mrx-31415/alcova/issues/30) | Measure and tune touch scrubbing | Experiment | [U1](https://github.com/mrx-31415/alcova/issues/29), [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [U3](https://github.com/mrx-31415/alcova/issues/31) | Offer an explicit touch preview | Build | — | `gpt-6.2-sol` | low | Sonnet 5.5 | medium |
| [U4](https://github.com/mrx-31415/alcova/issues/32) | Add a quick moment from the player | Build | [A](https://github.com/mrx-31415/alcova/issues/1) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [U5](https://github.com/mrx-31415/alcova/issues/33) | Add a private appreciation action | Build | [H2](https://github.com/mrx-31415/alcova/issues/18) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [U6](https://github.com/mrx-31415/alcova/issues/34) | Evaluate private playback intervals | Decision | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [U7](https://github.com/mrx-31415/alcova/issues/35) | Add ready-made themes | Build | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [U8](https://github.com/mrx-31415/alcova/issues/36) | Validate a custom theme format | Experiment | [U7](https://github.com/mrx-31415/alcova/issues/35) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |

## Plugins and clients

X1 is ready for an isolated experiment. Read its linked acceptance matrix before editing. The trial already
runs components and demonstrates failure cases. The new evidence is whether a minimal badge can run with only
granted data, return bounded content and fall back safely. Its separate Cargo workspace needs its own build
and tests. X2–X6 consume that result. A production loader, durable grants, revocation, release packaging and
native confinement still need design review before any installation feature can ship.
X10 lets a plugin add a picture or clip to a performer or scene, which Alcova stores, checks and serves under the
photo's access rules. X11 tests it with moving performer portraits, and X12 lets heavy plugin work run on another
computer with a graphics card. [Workers](v1/workers.md) is the design X12 starts: one bridge for every plugin's
jobs, here or on any computer and system, set up with one download and one pairing link. X13–X15 are its next
stages.
[Auto Seek, Curator and Discover as plugins](v1/plugin-split.md) proposes how X4, X5 and X6 fit together: which
plugins they become, what each may read, and in which order.

| Issue | Package | Deliverable | After | Codex | Effort | Claude | Effort |
|---|---|---|---|---|---|---|---|
| [X1](https://github.com/mrx-31415/alcova/issues/37) | Prove a least-privilege badge contract in the existing Wasmtime harness | Experiment | — | `gpt-6.3-astra` | medium | Opus 5.5 | medium |
| [X2](https://github.com/mrx-31415/alcova/issues/38) | Write a plugin author walkthrough | Document | [X1](https://github.com/mrx-31415/alcova/issues/37) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X3](https://github.com/mrx-31415/alcova/issues/39) | Design safe plugin discovery and updates | Experiment | [X1](https://github.com/mrx-31415/alcova/issues/37) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X4](https://github.com/mrx-31415/alcova/issues/40) | Test Curator as a recommendation provider | Experiment | [X1](https://github.com/mrx-31415/alcova/issues/37) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X5](https://github.com/mrx-31415/alcova/issues/41) | Test AutoSeek as a supervised worker | Experiment | [X1](https://github.com/mrx-31415/alcova/issues/37) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X6](https://github.com/mrx-31415/alcova/issues/42) | Scope an optional release discovery integration (parked) | Experiment | [X1](https://github.com/mrx-31415/alcova/issues/37) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X7](https://github.com/mrx-31415/alcova/issues/43) | Revalidate point-and-click scraper authoring | Experiment | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X8](https://github.com/mrx-31415/alcova/issues/44) | Start the Android phone app | Experiment | [P1](https://github.com/mrx-31415/alcova/issues/24) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X9](https://github.com/mrx-31415/alcova/issues/45) | Start the Android TV app | Experiment | — | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X10](https://github.com/mrx-31415/alcova/issues/99) | Let a plugin add a picture or clip to a performer or scene | Decision and build | [X1](https://github.com/mrx-31415/alcova/issues/37), [X5](https://github.com/mrx-31415/alcova/issues/41) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X11](https://github.com/mrx-31415/alcova/issues/100) | Test moving performer portraits as a plugin | Experiment | [X10](https://github.com/mrx-31415/alcova/issues/99) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X12](https://github.com/mrx-31415/alcova/issues/101) | Let a worker on another computer take a plugin's heavy jobs | Experiment | [X5](https://github.com/mrx-31415/alcova/issues/41) | `gpt-6.2-sol` | medium | Sonnet 5.5 | medium |
| [X13](https://github.com/mrx-31415/alcova/issues/121) | Run workers with one download and a pairing link | Build | [X12](https://github.com/mrx-31415/alcova/issues/101) | — | — | Opus 5.5 | medium |
| [X14](https://github.com/mrx-31415/alcova/issues/122) | Deliver plugins and their runtimes to workers | Build | [X13](https://github.com/mrx-31415/alcova/issues/121) | — | — | Opus 5.5 | medium |
| [X15](https://github.com/mrx-31415/alcova/issues/123) | Confine workers, wake them, and prove Windows and a second kind | Experiment and build | [X14](https://github.com/mrx-31415/alcova/issues/122) | — | — | Opus 5.5 | high |

## Decisions reserved for the maintainer

- Choose an enforceable merge policy or accept documented manual checks while the repository plan limits rules.
- Confirm a Docker Hub namespace and audience before mirroring.
- Decide on keeping watched parts (U6) separately.
- Select a plugin trust model before distribution. Decide on native client ownership after the device trials.
- Use the F inventory to prioritize remaining metadata, operator and entity gaps. Record unsupported cases explicitly.
