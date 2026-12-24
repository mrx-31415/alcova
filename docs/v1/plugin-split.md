# Auto Seek, Curator and Discover as plugins

**Design, being built.** How [Auto Seek](https://github.com/mrx-31415/stash-auto-seek) and
[Curator](https://github.com/mrx-31415/stash-curator), two plugins for Stash, come to Alcova: which plugins they
become, what each may read, what Alcova has to draw and keep for them, and in which order. [Where it stands](#where-it-stands) says what is built.

It follows the [plugin decisions](../decisions.md#plugins) and uses [workers](workers.md) for heavy work. It widens
the questions of [X4](https://github.com/mrx-31415/alcova/issues/40) (recommendations),
[X5](https://github.com/mrx-31415/alcova/issues/41) (Auto Seek) and
[X6](https://github.com/mrx-31415/alcova/issues/42) (new releases).

## Speed comes first

- **No page waits for a plugin.** Pages read what is already kept. With no such plugin on, they don't even ask.
- **What a plugin adds comes after the page,** in a request of its own, so a slow or failed one changes nothing else.
- **Only finished results are swapped in,** at once. Until then the ones before show.
- **Heavy work gives way:** one job per plugin at a time, at low priority, or on a worker machine.
- Each step measures its own requests with a large library before it leaves draft.

## The split

The line goes between what each part needs to know, not between the pages it had in Stash.

| Plugin | Does | Reads | Never gets |
|---|---|---|---|
| **Auto Seek** | Finds where things happen in a video: proposed moments, tracks for the timeline, where to skip to | One scene's video at a time | Anything about people, or other scenes |
| **Curator** | Learns a person's taste: lanes with reasons, scores, matchup pairs, the ladder, Insights | The catalogue that person may see, and that person's history, ratings and answers | Video, other sites, other people |
| **Discover** | Finds scenes that aren't in the library: today's Expand, later Performer Hunt | A short list of starting points, and what a stash-box answers | History, ratings, answers, scores, keys |

Each works alone. Picking covers with a model (Auto Cover) is a fourth plugin for the cover slot, with models of its
own, and isn't part of this design.

**Alcova keeps** access, playing, reviewing, undo, everything on the screen, and every answer a person gives. It also
has the plain way to do each thing, for when a plugin is off, slow or missing.

## What Alcova draws: five general views

A plugin has no code in the interface. These views take data from any plugin, and phone and TV apps can draw the same.

| View | A plugin gives | Without a plugin |
|---|---|---|
| **Tracks** under the player | Named rows over time: blocks, and a score from 0 to 100 for the curve between them | No tracks; moments as now |
| **Ranked list** | Scenes in order, each with reasons | A simple order: unwatched, favourites and well-rated performers first |
| **This or that** | Pairs of performers, studios or tags, and the ladder made from the answers | The page isn't there |
| **Map** | Points with a place and a group, and the groups' names | The page isn't there |
| **Leads** | Scenes that aren't here, as a grid and a deck to swipe | The page isn't there |

### Building blocks

One view for one plugin doesn't stretch far. So the views become **blocks** that any plugin can combine, in three layers:

| Layer | What | First ones |
|---|---|---|
| **Places** | Where blocks show | A page of the plugin's own with a link in the menu; then the pages of a scene, performer, studio and tag |
| **Blocks** | What shows | Text, numbers, bars, lines, changes, names, scene cards; then tracks, a choice between things, a question, and cards of things that aren't in the library |
| **Actions** | What a press does | Alcova's own: open, play from here, rate, tag, hide, start the plugin's work. And **answers**: Alcova keeps a choice at once and hands it to the plugin with its next job |

- A plugin gives data and never code. Alcova checks it, keeps it, and draws it in the person's theme and for their screen.
- Things in the library are given by ID. Alcova adds names, links and pictures, and leaves out what the person can't see.
- **No plugin scripts, not even in a sealed-off frame.** It would be slow, look foreign and not work in a TV app. When a plugin
  needs something new that others could use too, it becomes a block.

### One road for every plugin

So far each kind of plugin has its own road through Alcova: `portrait-clip`, `moments` with tracks, and `recommendations`
with pages each brought their own table, checks and view. That was right for finding out what is needed. It doesn't go on:
**a new idea should need a new plugin, not a new Alcova.** So everything a plugin hands over becomes one of three things:

| A plugin | What Alcova does with it | Today | Becomes |
|---|---|---|---|
| **Shows** something | Keeps it as blocks for a place, and draws it | Pages have blocks; tracks and lanes have views of their own | Tracks and lanes are blocks too, and a scene, performer, studio, tag and the start page are places like a plugin's own page |
| **Proposes** a change | Waits for a yes, makes the change itself, and can undo it | Found moments wait for a yes; portraits are taken as they are | One waiting list for moments, tags, performers, details and pictures |
| **Asks** something | Keeps the answer and hands it over with the next job | Not there | Matchups, "why", thumbs, one question at a time |

And one of each around them:

- **One job.** It is about one thing (a scene, a performer, a person's library, or a search) and its answer may hold any of
  the three. Which reads, places and proposals it may use is in its permissions, as now.
- **One place where results are kept,** by plugin, what they are about, and for whom, with the same rules for access,
  size, age and removal.
- **One look.** Names, pictures, colours, empty and waiting states, errors and progress come from Alcova's blocks. Polish on
  a block reaches every plugin.

The test for each step is a plugin nobody planned for. These should all fit without a change to Alcova:

| Made-up plugin | Shows | Proposes | Asks |
|---|---|---|---|
| Finds who is in a scene | Faces along the video, on the scene's page | Performers | "Is this the same person?" |
| Rates picture quality | A number on the scene's page, and a page with the worst ones | A tag | |
| Suggests what to delete | A page of scenes with the space each takes | | "Keep or not?" |
| Keeps a diary | Bars by month, on its own page | | |

**Order.** Matchups come next and bring *asks*, built on the common store rather than beside it. Then the scene's page
becomes a place, with Auto Seek's tracks as its first block. Then lanes. Then Expand, whose cards of things that aren't here
are the last new block Curator needs. What exists keeps working meanwhile: old kinds are read as the new ones.

Curator tries them out: Insights needs a page and charts, matchups need a choice and answers, and Discover needs cards of things
that aren't here. Auto Seek's tracks and the ranked lists then move to the same blocks.

Names are Alcova's own items wherever they can be: a track or a reason points to a tag, a performer or a studio by
ID. So it is translated, linked and hidden like that item everywhere else.

## Auto Seek

One job per scene, of the **moments** kind that [workers](workers.md#1-jobs-kinds-own-their-inputs-and-results)
plans, on the server or a worker machine. Its result has three optional parts:

| Part | What | Checked |
|---|---|---|
| `moments` | Start, end, label, how sure | Inside the video, known labels, at most 1,000 |
| `tracks` | Rows of blocks and scores, with their spacing | Inside the video, in order, values 0–100, a cap on rows and size |
| `firsts` | For each label, when it is first clearly seen | Inside the video |

- **Moments are proposals.** They wait for review and are added as one run that can be undone. One that was refused
  isn't proposed again, and one that a person edited is theirs: a new scan never replaces it.
- **Labels are matched to tags once,** in the plugin's settings: Alcova suggests a tag by name and alias, and the
  administrator decides. A label without a tag still shows as a track.
- **Skip intro** is Alcova's button. Which labels count as the start is each person's own setting, so choosing
  another needs no new scan.
- **Tracks and moments belong to the scene** and are the same for everyone who may see it. They are made again when
  the file, the model or a setting that changes them does; the old ones stay until then.
- Scene tags, automatic adding, many scenes at once and a timeline that fills in while scanning come later.

## Curator

A program Alcova starts and watches, not a component in the sandbox: building a model of a large library takes
minutes and more memory than a component gets. Pages never wait for it.

1. Alcova writes a **snapshot** for one person: only scenes they may see, with tags, performers, studios, plays, Os,
   ratings, favourites and answers. No paths, file names or keys, and nothing about anyone else.
2. Curator builds and returns a whole **edition**: lanes, scores, the ladder, a supply of pairs, Insights.
3. Alcova checks it (known IDs, no scene twice, sizes) and swaps it in at once. Until then, and if the build fails,
   the one before stays.
4. **Every request applies access again.** A scene, or a reason naming a performer, that the person can't see any more
   is left out, however old the edition is.

- **One taste per person.** Nobody sees another person's lanes, answers or Insights, administrators included. Each
  person turns recommendations on for themselves; until they do, no snapshot of them is made.
- **Reasons are data:** a kind from a list, the items it is about, and how much it counts, for or against. Alcova writes
  the sentence.
- **All seven lanes** come together, since they are read from one model. A lane plays on like a collection does.
- **Matchups:** Curator sends pairs ahead, so the next is there at once and a pick never waits for a build. First
  performers, with Curator's own pairs, Climb and the ladder. Then studios and tags, tournaments and quick rounds.
- **It learns from what Alcova already keeps.** Which parts of a video were watched
  ([U6](https://github.com/mrx-31415/alcova/issues/34)) may be added if that is decided. It is never required.
- **Lanes first, maps after.** The maps of Insights are more than half of a rebuild, and nothing else needs them. So lanes
  are handed over as soon as they are ready, and the maps are made afterwards, less often.
- **It runs on the server** unless the administrator picks a worker machine, and is told that people's histories
  would go there.

### Answers belong to Alcova

Matchup answers, tag likes, "not interested" and "why" answers are kept in Alcova's database per person, beside ratings
and favourites. They are in its backups and survive removing Curator. The ladder and everything learned is Curator's,
and can always be made again from them.

Answers are kept as they were given, one row each with a time, so an answer can be undone and another plugin can
learn from the same ones. Matchups never change a rating unless the person asks for it.

### Bringing answers from Curator for Stash

Someone who already answered hundreds of questions shouldn't start over:

- It works on a copy of Curator's database, which is only read. The answers go to the person who does it.
- Curator knows items by Stash's IDs. Alcova has those for a library copied from or synced with Stash, so that comes
  first.
- **Brought over:** performer, studio and tag matchups, tag likes, thumbs and "why" answers, the shortlist and hidden leads.
- **Left behind:** models, lanes and caches, which are made again, and plays, which come from Stash itself.
- A preview counts what will come and what has no match here. Doing it twice adds nothing twice, and it is one run
  that can be undone.

## Discover

Discover asks what is new around a few starting points and gathers the answers into leads. Alcova does the asking:

1. Alcova hands Discover the person's **starting points**: some performers, studios and tags with their IDs at the
   stash-box. Without Curator these are favourites. With it, the person can let Curator suggest them.
2. Discover asks for scenes around them through a small set of questions Alcova offers, such as "scenes with this
   performer since this date". Alcova adds the key, keeps to a limit and asks only the databases that are set up.
3. Alcova marks which leads are already in the library, by ID and fingerprint, counting only what the person may see.
4. Alcova asks Curator to **score** the leads. Without Curator they are sorted by date.

**What this keeps private, and what it doesn't.** The stash-box sees which performers, studios and tags are asked
about, as it does with Curator today, and Discover sees that same list. That says something about a person's taste,
so the page says it before the first search, and the person can choose the starting points themselves. History,
ratings, answers and scores stay in Alcova and Curator.

- **Leads are kept per person.** In a shared list, one person's leads would show another's favourites.
- **Nothing is asked by itself** until the person turns on a schedule.
- **First version:** the grid, filters, shortlist, "not interested", "already here", and the deck. Then sending one
  scene to Whisparr, always by a press, with the address and key kept by Alcova. Then Performer Hunt.

### Scoring, the only link between the two

Alcova sends Curator a list of candidates described by tags, performers, studio and date, for one person. Curator
returns a score and reasons for each. It doesn't learn where they came from, and Discover never sees the scores.
Scoring uses the edition that is there and isn't a build. If no answer comes in time, the leads show sorted by date.

## New permissions

| Permission | Gives | For |
|---|---|---|
| `scene.video` | The video of the scene the job is about (planned in workers) | Auto Seek |
| `catalogue` | Scenes, tags, performers and studios one person may see, without paths | Curator |
| `person.taste` | That person's plays, Os, ratings, favourites and answers | Curator |
| `person.starts` | That person's starting points, and nothing on why | Discover |
| `service.search` | Alcova's own questions to the databases that are set up | Discover |

The administrator allows a plugin these; `person.*` also needs each person's own yes.
**A plugin can't have `person.taste` together with `service.search` or sites of its own.**

This rule covers what Alcova hands over. A program could still open a connection itself until programs are confined
([X15](https://github.com/mrx-31415/alcova/issues/123)). Until then Curator only comes from the official source, and
the page doesn't claim more than that.

## One ranking for Stash and Alcova

Whether the Stash plugins keep growing isn't decided, and doesn't have to be. Curator's features, model, lanes and
explanations are Go code that can be kept once, with the library as input and an edition as output, and a thin layer
around it for each app. Reading Stash, its hooks and its interface stay in the Stash layer. Auto Seek's scanning and models can be
shared the same way.

**It comes loose.** The build of Curator 0.78.1 ran without changes on a database that held only made-up scenes, tags,
performers and plays, in a container without network or Stash. Two runs gave the same model.

| Made-up library | Whole build | Without the maps | After one changed rating, without the maps | Memory |
|---|---|---|---|---|
| 6,000 scenes | 39 s | 17 s | | 0.5 GB |
| 24,000 scenes | 215–221 s | 98 s | 47 s | 2–3.5 GB; 0.4 GB after one change |

The 24,000-scene library had 8,000 tags and 10,000 performers. The times are from a desktop with 8 threads that was busy
with other work, given 3 or 4 of them, so they are upper bounds rather than exact. Its memory follows the limit it is
given: 3.5 GB in a 4 GB container, 2 GB when told to stay near 1.2 GB, in the same time. So Alcova gives it a limit.

Of the 47 seconds, 35 go to how alike performers are. A rating may not change that; if so, keeping it between builds
could bring an update to about 12 seconds. That is checked first in step 4.

## Order

Each step is useful alone and is its own pull request or a few. Auto Seek and Curator share little and can be built side by side.

| Step | What | Shows |
|---|---|---|
| 1 | Auto Seek: moments for review | That workers carry a second kind |
| 2 | Tracks under the player, and Skip intro | That a plugin can fill a view without code in it |
| 3 | Answers in Alcova, the simple ranked list, and Curator as its provider with made-up data (X4) | Access, no history, a slow or failing plugin |
| 4 | Curator for real: seven lanes with reasons, and bringing answers over | Speed and memory with 25,000 scenes |
| 5 | Discover: leads, shortlist and deck, scored by Curator | The link between two plugins |
| 6 | Performer matchups and the ladder; then studios and tags | Answers that change the lanes |
| 7 | Insights: "Your taste", then the maps | |

Every step is tested with fake plugins that answer wrongly, late or not at all, and with two people who may see
different libraries.

## Where it stands

All of it is in drafts, not in a release.

| Part | State |
|---|---|
| Auto Seek: moments to review, tracks with colours, a scan that fills in | Built |
| Curator: seven lanes with reasons | Built |
| Blocks: a page of its own, text, numbers, bars, lines, changes, names, scene cards | Built, with Curator's "Your taste" as the first page |
| Installing, updating, going back and removing, from sources the server names | Built |
| A choice and answers, for matchups, on the common store | Next |
| Things that aren't in the library, for Discover | After that |
| Zoom on tracks; blocks on other pages; the maps | Later |

## Left out for now

- Curator's Prune, performer takes and comments.
- Several plugins mixed into one ranked list: a slot has one provider.
- Learning from other people's taste.

## Still to decide

1. **Is Discover a component or a program?** Suggested: a program. The server runs programs today and can't load
   components yet. It uses only Alcova's questions, so it can become a component later without changing what it does.
2. **How often does Curator build?** Suggested: the lanes a few minutes after the last new answer, rating or play, never
   while a video is being converted, and at most every half hour. The maps once a night if something changed.

Settled since the first version: **tracks** hold at most 60 rows and 108,000 scores in all, which is every row of a
five-hour video at ten seconds. Forty rows of a four-hour video are 137 KB, and 39 KB as sent. A protocol line may be
1 MB for plugins that find moments.
