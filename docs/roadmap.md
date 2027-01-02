# Alcova product roadmap

This is a sequence of outcomes, not a release commitment.
[Decisions](decisions.md) still govern scope. Check the [implemented API](v1/openapi.json) before relying on
[planned endpoints](v1/api.md). Work in `server/`. The root apps, SDK and extension are [prototype evidence](prototype.md).

## Product direction

Make a local library easy to browse, play and repair before taking responsibility for another application's data.
Someone moving from Stash should be able to verify what came across, recover from mistakes and keep using Stash
while evaluating Alcova. The way in is a connection: connect to Stash for a complete first copy ([H8](https://github.com/mrx-31415/alcova/issues/86)),
keep the two in sync while both are in use ([H9](https://github.com/mrx-31415/alcova/issues/87)), send changes made in Alcova back (decided in [H7](https://github.com/mrx-31415/alcova/issues/23), built in [H11](https://github.com/mrx-31415/alcova/issues/120)), and move
for good when ready ([H10](https://github.com/mrx-31415/alcova/issues/88)). Sending back starts off and begins with a dry run. When both sides changed the
same field, nothing is overwritten: the person chooses. Nothing writes to Stash until sending is turned on.

After that, in this order, a user should be able to:

1. Run plugins on a Windows or Mac computer too.
2. Use Alcova from an app of its own on Android TV and on an Android phone.
3. Get recommendations as in Curator, with matchups and Expand.
4. Find scenes by a picture.
5. Install plugins by others.

What is left of each is in the [open issues](https://github.com/mrx-31415/alcova/issues). What is done is in the
[changelog](../CHANGELOG.md) and the [closed issues](https://github.com/mrx-31415/alcova/issues?q=is%3Aissue+is%3Aclosed).
This page has no status of its own, so the two can't disagree.

Performance and release quality apply throughout. Start measurements before changing loading or card layout.
Do not block unrelated work on an experiment. A negative result with measurements closes the experiment.

## How the issues are written

Each issue starts with what changes for the person using Alcova, when it is done, how to review it on the test
address and what is out of scope. Technical pointers for the agent come last. Labels give the type, the status
(`status: ready`, `waiting`, `in progress`, `parked`), the area and `next` for what to take first. Where a label and the
issue's text differ, the text is right.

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
- Choose an enforceable merge policy or accept documented manual checks.
