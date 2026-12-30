# Interactive pages made by plugins

**Design. The first step is built**, see [what works now](#what-works-now). How a plugin can add actions and whole interactive pages that work on a computer, a phone and
a TV, also in apps that don't exist yet. It goes on from [pages](plugin-pages.md), which only show data, and from the
places, blocks and actions proposed in [#181](https://github.com/mrx-31415/alcova/pull/181).

## The idea

**A plugin says what a page is for. Each client decides how that looks.**

A plugin never gives positions, sizes, colours or code. It picks a *shape*, such as "search and results" or "one at a time",
and fills its parts with blocks. Every client knows the few shapes and draws each in the way that suits its screen.
What happens on a press is worked out by the server, so a client only draws and passes on what was pressed.

| Part | Is | Example |
|---|---|---|
| **Shape** | What kind of page it is | `explore` |
| **Values** | What the person has chosen so far | Frames to look like, a filter |
| **Sources** | Questions Alcova answers from those values | A visual search |
| **Blocks** | What shows | Moments with pictures |
| **Actions** | What a press does | Play, add to "more like" |

## Shapes

| Shape | For | Computer | Phone | TV |
|---|---|---|---|---|
| `read` | Numbers and lists, as pages are now | Two columns | One column | One column, moves by section |
| `explore` | Choosing and seeing results at once | Controls at the side, results beside them | Results, controls in a sheet from below | Results, controls to the left |
| `review` | One thing at a time, with an answer | Large picture, buttons and keys | Card to swipe, and buttons | Large picture, a row of buttons |
| `compare` | Choosing between two to four things | Side by side | Side by side or above each other | Side by side, left and right choose |
| `watch` | Something along a video | Player with rows below and a list beside | Player on top, rows and list in tabs | Full player, rows over the picture |

A shape has fixed parts: `main`, and where it makes sense `controls`, `detail` and `start` (what shows before anything is
chosen). A new shape is a change to Alcova, and should be rare.

## Actions

An action has a name and says what it does. How it is reached is the client's business:

| | Mouse | Touch | Remote |
|---|---|---|---|
| The `first` action | Click | Tap | OK |
| `more` actions | Buttons on the card, right click | Hold | Hold OK |
| An answer in `review` | Button or key | Button or swipe | Button |

Every action can be reached with arrow keys and OK alone. Swiping, dragging and hovering are only ever a quicker way.

What an action can do is a fixed list: open or play something, set a value or add to it and take from it, go to a page with
values filled in, answer, propose a change, or start the plugin's work.

**Actions elsewhere.** A plugin can also offer an action in a place of Alcova's: the player, a moment, a scene, a performer,
a studio or a tag. It gets the thing and, in the player, the time. Such actions are in one menu, after Alcova's own.

## What works now

Two examples are in [server/fixtures/screens](../../server/fixtures/screens): *More like this*, which uses visual search, and *Not
seen for long*, which has nothing to do with pictures. Neither has a program. Their manifest asks to add `screens` and names a file
for each page:

```toml
manifest = 1
id = "more-like-this"
name = "More like this"
version = "0.1.0"
protocol = 1
adds = ["screens"]
screens = ["alike.json"]
```

A plugin that also does other work has its `command` and the rest as before. The page:

```json
{
  "id": "alike", "name": "More like this", "icon": "alike", "shape": "explore",
  "values": {
    "like": {"kind": "times", "most": 16},
    "unlike": {"kind": "times", "most": 16},
    "filter": {"kind": "scene_filter"}
  },
  "sources": {
    "found": {"ask": "visual.search", "like": "$like", "unlike": "$unlike", "filter": "$filter"},
    "lately": {"ask": "scenes", "sort": "my.last_played", "desc": true, "where": {"field": "my.last_played", "op": "gt", "value": {"days_ago": 3650}}}
  },
  "start": [
    {"block": "text", "text": "Open a scene and press “More like this” near its title, where the video shows what you look for. These are the ones you watched last."},
    {"block": "scenes", "of": "@lately"}
  ],
  "controls": [
    {"block": "chosen", "title": "More like", "of": "$like"},
    {"block": "chosen", "title": "Less like", "of": "$unlike"},
    {"block": "filter", "title": "Only in", "of": "$filter"}
  ],
  "main": [
    {"block": "moments", "of": "@found", "more": [
      {"name": "More", "icon": "plus", "do": "add", "to": "$like"},
      {"name": "Less", "icon": "minus", "do": "add", "to": "$unlike"}]}
  ],
  "offers": [{"in": ["player", "moment"], "name": "More like this", "set": {"like": "here"}}]
}
```

`$` is a value and `@` is a source. There are no conditions, sums or loops, and there won't be: that would be a programming
language, and a poor one. What needs thinking goes into the plugin's program.

| | Now |
|---|---|
| Shapes | `read`, `explore`, `review` |
| Values | `times`: moments or stretches of scenes, the oldest makes room when there are more than `most`. `scene_filter`. `choice`: one of 2 to 20, each with a `name` and a `value`. `listed`: one of what a request of the plugin lists. With `new`, the request that adds one, people can add their own: it gets `request` and the name, and the list is asked again. [More](#lists-that-go-with-tags) with `tag`, `parents` and `link` |
| Sources | `visual.search`: `like`, `unlike`, `filter`. `scenes`: `filter`, `sort`, `desc`, and `where`, a condition as in `/scenes/query` that always counts |
| Blocks | `text`, `chosen`, `filter`, `choice`, `pick` for a `listed` value, `review`, `moments` with up to 4 actions in `more`, `scenes` |
| Actions | `add` to a list of times. It leaves the other lists of the page. Opening it is always there and needs no words |
| Offered in | `player`, `moment` |
| Icons | `alike`, `label`, `history`, `heart`, `moment`, `scene`, `person`, `tag`, `studio`, `collection`, `search`, `chart`, `plus`, `minus`. One for the page, which goes with it in the menu and where it is offered, and one for each action |

- In `where`, `"$age"` becomes the value of that choice, and `{"days_ago": 30}` the time that many days ago.
- `player` is wherever a client has room for it beside a video. The web app has it near the title, so the player's own bar stays short.
- `start` shows in place of `main` while a visual search has nothing to look for.
- A stretch counts as the middle of its frames, and what is unlike counts half as much as what is like. Scenes something was
  chosen from aren't among the results. With several models the one with the most frames is used.
- A mistake in a page shows under Settings, Plugins, and the plugin can't be turned on.

`GET /me` lists the pages and what they offer. `POST /screens/{plugin}/{screen}/query` shows one:

```json
{"values": {"like": [{"scene": 812, "at": 453.5}]}, "press": {"block": "main.0", "action": 1, "thing": {"scene": 77, "at": 124.5}}, "draws": ["text", "moments", "scenes", "chosen", "filter", "choice", "pick", "review"]}
```

The answer has the values as they are then and the blocks to draw. `more` with a block and its `next` gives only what follows.

### A page to answer on

`review` shows one picture after another. The plugin says what comes next and what can be said, and keeps the answers, with
[requests of its own](plugin-api.md). The page only says which request is for what:

```json
{
  "id": "sort", "name": "Sort pictures", "shape": "review",
  "values": {"kind": {"kind": "listed", "ask": "kinds", "list": "kinds", "id": "id", "name": "name", "new": "add-kind", "tag": "tag", "parents": "parents", "link": "link-kind"}},
  "controls": [{"block": "pick", "title": "Sort by", "of": "$kind"}],
  "main": [{"block": "review", "with": {"kind": "$kind"},
    "ask": {"next": "next", "choices": "choices", "save": "save", "skip": "skip", "undo": "undo", "picture": "dress"}}]
}
```

| Request | Gets, besides what is in `with` | Gives |
|---|---|---|
| `next` | `count`, and `waiting`: `scene` and `at` of what the client still has | `items`, each with `views` of one scene: `scene`, `at`, `rating` with `says` and `revision` if there is one, and `likely`, optional. `unavailable` if it can't get any. `checking` while it looks at pictures itself first |
| `choices` | | `groups` with a `name` and `choices`, each with an id and a `name`. `sets` with a `name` and `says`, to answer with one tap |
| `save` | `request`, `scene`, `at`, `says`, and `revision` when the picture had a rating | `receipt` |
| `skip`, optional | `request`, `scene`, `at` | `receipt` |
| `undo`, optional | `request`, `receipt`, and nothing of `with` | `rating` with `says` and `revision`, if the picture had one before |
| `picture`, optional | `request`, `button` with the ids a button says yes to, `picture` with `scene`, `at` and `part`, or null to choose by itself again. Nothing of `with` | From then on `likely` gives it first, to that person |

- `next_with` names choices of the page that go with `next` only, such as `"next_with": {"last": "$order"}`. When one changes, the pictures that
  waited are dropped and asked for again.
- One of those choices can be a short round instead of picture after picture, for something rare that is taken for something else: `"against": {"by": "order", "is": "round", "ask": "classes",
  "list": "classes", "id": "class", "name": "name", "field": "apart", "parents": "parents", "tag": "tag", "draw": "draw-round", "send": "against", "tags": "tags"}`. While `order` is `round`, `next` isn't asked.
  `draw-round` gets what is in `with`, `against`: one that this can't be together with, from `apart` in the answer to `classes`, and two `tags` to look under. Those are the tags of its `parents` at first, and people can
  choose others. It gives `items` with `scene` and `at`, once. The page keeps them through a reload, asks which of the two each is, both, neither or can't tell, saves that with `save` as an answer about both, and ends.
- `"checking": {"done": 17, "left": 31}` says that more may pass. The page shows how far it is and asks again every two seconds until it has
  enough, so `items` holds only what passed. A `note` of one line may say why nothing comes, such as that no model is on.
- `says` is an object with an answer for each choice: `yes`, `no`, `unsure` or a word of the plugin's. What isn't in it
  wasn't judged.
- `likely` is what is probably in that picture, up to 8 with a `name` and `says` like `sets`, the likeliest first. People choose as many as fit
  and then save. One can say several things, such as a thing with its trim. They come with the picture and stay where they are while it is
  looked at, so give what is known at once and leave the rest out. `pictures`, up to 3 with `scene`, `at` and perhaps `part` (left, top, right and bottom of it, from 0 to 1), say what it looks like: the first
  is shown on the button. Give the same ones each time, so that people come to know it. One that is likely in the next picture too keeps its place.
- One of `likely` can have `sure`, from 0 to 1: how likely it is that this is the whole answer. From 0.9 the large button saves it as long as nothing else is chosen,
  so people only confirm. Only give it when it was measured on answers that weren't learned from.
- A choice can say what it is under with `parents`, ids of others in the same answer, and what it looks like with `pictures`, as in `likely`. What has
  something below it then shows as a group. People hold it and slide to what is in it, on a wheel around their finger, and resting on one opens what is below that.
  A tap opens the wheel too, so it works with a mouse and a remote. Holding one of `likely` shows the others below what it is under: with two of those, one on each side.
  When all `sets`, four at most, answer only the choice that is asked about, they are at the bottom of the page, under the thumb. Holding yes or no there adds what else is in the picture, or what it is instead. Give the choices in the same order each time, so that people learn the way to each.
- `"tally": "tally"` names where `choices`, `save`, `skip` and `undo` say how far it is: up to 4 `counts` with a `name`, `n` and perhaps `of` for a goal,
  and `say` for one line such as what is missing. The page shows the last one it got.
- The id of a choice is called `choice`. With `"key": "class"` it is called `class`.
- When the plugin is found, Alcova checks that its requests take and give these fields.
- The next picture is there at once: an answer is sent behind it. If that fails it is sent again with the same `request`, also after
  a reload, so the plugin has to know a `request` it had before. An answer that is refused comes back with its picture.
- What was judged is exactly what was shown: a picture that isn't there yet, or can't be shown, can't be answered.
- An app that can't draw `review` says so. Half an answer would be a wrong one.

### Where a review begins

A plugin that learns from the answers has nothing to go by at first. With `start` the page says so, and lets people point it somewhere:

```json
"start": {"mode": "mode", "names": {"tags": "Tagged scenes", "any": "All scenes", "alike": "Similar pictures", "wait": "Learning"},
  "first": ["tags", "any"], "soon": ["wait"], "tags": "tags", "say": "Find one clear example"}
```

- `mode` is where `next` says how it found what it gives, and `names` is what the page calls that.
- `first` are the ways from before anything was learned. After the first `yes` the page asks `next` again, and what it gives takes the place of
  what waited. The picture someone is looking at stays.
- `soon` are the ways that say something better comes in a moment. The page asks again every two seconds.
- `tags` is where `next` takes up to 20 ids of tags to look under first, and says which it used. Left out it chooses itself, and `[]` is none.
  People see them with `say` until something was learned, and can take them out or add others. They are hints: they say nothing about a picture.

### Lists that go with tags

A list whose items can stand for Alcova's tags names where: `"tag": "tag", "parents": "parents", "link": "link-class", "alone": "alone"`. People then choose in a window
with a search and two trees: what is in the list, and all their tags. A tag nobody added yet is added with `new`, which gets its name and `tag`. A new name
becomes a tag in Alcova first, and then an item that stands for it. It can also be added only to the list, without a tag.

- `tag` is where each item has the id of its tag, or `null`. An item with a tag is shown under the name the tag has now. `parents` is where it has the ids of the items it is under.
- In the tree an item with a tag is also under the items of the nearest tags above it. The plugin asks `tags.tree` to know the same.
- `link` says which tag an item stands for. It gets `request`, the id under its own name, and the tag, or `null` for none. Alcova never links by itself:
  for an item with the name of a tag it asks first. One item for each tag is for the plugin to watch over.
- `alone`, optional, is where an item says that someone wants it without a tag, so the page doesn't ask again. `link` gets it as `true` with `null`
  for the tag, and a tag clears it.
- `note`, optional, is where an item has a few words about it, such as how much there is of it. They are beside its name.
- `marks`, optional, are up to four things to say of each item with a switch: `"mark": "mark-class", "marks": [{"field": "detail", "name": "A detail of something else"}]`.
  Each item says under `field` whether it is so, and `mark` gets `request`, the id and that field as `true` or `false`.

### A page about what was answered

`list` shows all of a list with its numbers, and lets someone change what is chosen from it. `answers` shows what they answered before about that one,
as pictures by answer, to look at and change one by one or many at once:

```json
"values": {"thing": {"kind": "listed", "ask": "things", "list": "things", "id": "choice", "name": "name", "revision": "revision", "counts": "counts", "about": "about",
  "edit": "save-thing", "away": {"ask": "retire-thing", "field": "away"}, "join": {"preview": "preview-join", "ask": "join-things", "undo": "undo"}}},
"main": [{"block": "list", "title": "Things", "of": "$thing", "opens": {"name": "Sort by it", "screen": "sort", "value": "kind"}},
  {"block": "answers", "key": "choice", "with": {"choice": "$thing"}, "at": "given", "says": ["yes", "no"], "order": "$order",
    "ask": {"list": "given", "choices": "names", "save": "change", "undo": "undo"}}]
```

With `new` the list gets a button that adds to it, one of the tags or a name of their own, and then opens what was added.

What a list names besides, each of it optional:

- `counts` is where an item has an object with a number for each word, such as `{"yes": 41, "no": 7}`. `about` is where its description is.
- `edit` gets `request`, the id, the name and the description. An item that stands for a tag goes by the tag's name, so there only the description is changed.
- `revision` is where an item has its version. It goes with each change, so that the plugin can refuse one of something that changed meanwhile.
- `away` puts one away without losing what was said of it: `ask` gets `request`, the id and `field` as `true`, or `false` to take it back. `ask` of the list also
  gives those that are away when it gets `field` as `true`.
- `join` makes two one. `preview` gets `from` and `into`, with a version also `fromRevision` and `intoRevision`, and gives how many answers are `moved` and on how many
  pictures the two `disagree`. `ask` does it and gives a `receipt`, and `undo` takes that.
- `apart` is which of the list can't be so at the same time: `"apart": {"ask": "keep-apart", "field": "apart"}`. Each item has the ids of those under `field`, and `ask` gets `request`,
  the id and `with`, all of them as they are to be. It holds both ways, which is for the plugin to see to.

`opens` of the block `list` leads to another page of the plugin with this one chosen. The requests of `answers`:

| Request | Gets, besides what is in `with` | Gives |
|---|---|---|
| `list` | `says`, `count`, `after`, and `order` if the block has one | Under `at`: `scene`, `at`, `says` and `revision` of each, only of the person who asks. `more` for `after`, or null |
| `choices` | | As for `review`, for the names |
| `save` | `request`, `scene`, `at`, `revision`, `says` with what changed, and `clear` with the ids that are taken away | `receipt`, and `rating` with `says` and `revision` as they are now |
| `undo`, optional | `request`, `receipt`, and nothing of `with` | `rating`, if there is one |

- `says` can be empty when something is cleared. One answer can follow from another: `list` then gives the picture without the id among its `says`, and there is nothing to
  take away.
- `order` names a choice of the page. The gallery shows it beside the answers.

The pages of a plugin are beside each other at the top of each, as the menu has one line for all of them.

The example is [server/fixtures/screens/picture-review](../../server/fixtures/screens/picture-review), with pages
that have nothing in common.

### Learning, and an exam

`exam` is for a plugin that learns one thing from people's answers and has to show that it did. It is alone on a page of the shape `review`:

```json
{"block": "exam", "key": "kind", "with": {"kind": "$kind"},
  "ask": {"list": "learned", "start": "learn", "step": "learn-on", "stop": "learn-stop", "draw": "exam",
          "next": "exam-next", "answer": "exam-answer", "undo": "exam-undo", "result": "exam-result"}}
```

| Request | Takes | Gives |
|---|---|---|
| `list` | `with` | `runs` and `rounds`, as below |
| `start` | `with`, `request` | A run |
| `step` | `request`, `run` | The run, a little further. Alcova asks for the next step until it is `ready`, `blocked` or `cancelled`, also when the page is closed |
| `stop` | `request`, `run` | The run |
| `draw` | `request`, `run` | A round. While it is `drawing` Alcova asks again. One that isn't done yet is given again |
| `next` | `round` | `done`, `total` and the next `items`, each with `item`, `scene` and `at` |
| `answer` | `request`, `round`, `item`, `answer`: `yes`, `no` or `unsure` | The round. Answers come in order, one at a time |
| `undo` | `request`, `round`, `done` as the page shows it | The round |
| `result` | `round` | `verdict`: `pass`, `fail` or `unknown`. `judged`, `low`, `high`, and `bands` with `band`, `yes`, `no` and `unsure`. The band `sure` is where the plugin would say yes. Optional: `precision` and `recall`, `sure` for how many scenes it would say yes to, and `excluded` for how many couldn't be looked at. All parts are from 0 to 1 |

- A run has `run`, `state`, `done`, `total` and `note`. The states are `sample`, `measure`, `label`, `fit`, `check`, `ready`, `blocked` and `cancelled`. The note says why it waits or stopped:
  `ok`, `waiting`, `answers`, `vectors`, `studios`, `model`, `labels`, `limit` or `changed`. With `answers`, optional, it says how many it has: `yes`, `no`, `minimum`, and which are `short`.
  Optional `hybrid` is `few-checks` when there were too few answers to let the vision model check what is found. The page then says so.
- A round has `round`, `run`, `state`, `done` and `total`. The states are `drawing`, `open`, `done` and `short`, when too few pictures are left.
  It is `few-sure` when the plugin would say yes too seldom to be judged. `total` is then how often, and nobody is asked. A round is `replaced` when a newer one took its unanswered pictures.
- **People judge without knowing what the plugin thinks.** The plugin gives nothing about it before the round is done, and `next` has no place for it.
- Pictures of an exam shouldn't be ones the plugin learned from. Whole studios kept apart are better, since videos of one studio look alike.
- The same `request` sent again must not count twice.

With `compare` in `ask`, someone can also tell apart two things that look alike, in pictures the plugin chose: `"compare": {"start": "compare", "next": "compare-next", "answer": "compare-answer",
"undo": "compare-undo", "result": "compare-result"}`. The page offers it for a run that is `ready` or `blocked` and has in `answers.apart` one with `pair`: `class`, `name` and `pair`.

| Request | Takes | Gives |
|---|---|---|
| `start` | `request`, `run`, `peer`: the other's id, and optional `signs` with `target` and `peer`: what to look for, up to 60 letters each, shown with the two names | The comparison: `run`, `peer`, `done`, `total`, `state`: `open` or `done`, and the `signs`. Begun already, it is given again. A run has it as `panel` |
| `next` | `run` | As in an exam |
| `answer` | `request`, `run`, `item` and `answer`: `target`, `peer`, `both`, `neither` or `unsure` | The comparison |
| `undo` | `request`, `run`, `done` | The comparison |
| `result` | `run` | `groups`, each with `part`: `check` for pictures taken at random or `train` for ones chosen because they are hard, `pool`, `studios`, and `cells` with `answer` and `n` |

The two parts are shown apart, as together they would say nothing about how often the plugin is right. It should learn nothing from these answers.

With `pair` in `ask`, someone can say which of two things that get mixed up is in a few pictures, for the plugin to learn from: `"pair": {"list": "pairs", "start": "pair", "next": "pair-next",
"answer": "pair-answer", "undo": "pair-undo", "result": "pair-result"}`. It belongs to what `with` says, not to a run.

| Request | Takes | Gives |
|---|---|---|
| `list` | `with` | `round`: the newest or null, `peers`: the others it can be about, with `class` and `name`, and `more`: whether another round with the same one makes sense |
| `start` | `with`, `request`, `peer` | A round: `round`, `peer`, `done`, `total` and `state`: `open` or `done`. One that isn't done is given again |
| `next` | `round` | `items`, as in an exam |
| `answer` | `request`, `round`, `item` and `answer`: `target`, `peer`, `both`, `neither` or `unsure` | The round |
| `undo` | `request`, `round`, `done` | The round. The last answer can be taken back too |
| `result` | `round` | How often each was said, by those five words |

An answer is one about each of the two: `target` is yes to the first and no to the other. Only pictures the plugin may learn from belong here, none of an exam.

`list` of the exam can give `unchanged`: an exam was about just what the plugin would learn from now. The page then says that new answers help more than another exam, and still allows it.

### Scenes for a tag

`suggest` is for a plugin that finds scenes for a tag, for someone to say about each whether it gets it. It is alone on a page of the shape `review`:

```json
{"block": "suggest", "key": "kind", "with": {"kind": "$kind"},
  "ask": {"list": "finds", "start": "find", "step": "find-on", "stop": "find-stop", "next": "find-next", "decide": "find-decide", "undo": "find-undo", "added": "find-added", "more": "find-more"}}
```

| Request | Takes | Gives |
|---|---|---|
| `list` | `with` | `tag`: the tag's id, `find`: the newest one or nothing, and `why` nothing can begin: `ok`, `tag`, `exam`, `definition`, `index` or `model` |
| `start` | `with`, `request` | A find |
| `step` | `request`, `find` | The find, a little further. Alcova asks for the next step until it is `ready`, `blocked` or `cancelled`, also when the page is closed |
| `stop` | `request`, `find` | The find |
| `next` | `find`, `later`, `limit`, and `after` from the time before | `items`, each with `item`, `revision`, `scene` and `at`, `after` when there are more, and `counts` |
| `decide` | `request`, `find`, `item`, `revision`, `answer`: `added`, `rejected` or `later` | `item`, its new `revision`, and `counts` |
| `undo` | `request`, `find`, `item`, `revision` | The same. It can be suggested again |
| `added` | `find`, `limit`, and `after` | Optional. `items` that got the tag, for a second look, and `after` |
| `more` | `request`, `find` | Optional. A find that looks for more. What was said stays |

- A find has `find`, `tag`, `state`, `done`, `total`, `note` and `counts`: `open`, `later`, `added`, `rejected` and `gone`. The states before it ends are `rank` and `check`. The page shows what there is while it goes on.
- **The plugin only suggests.** The page puts the tag on with `PATCH /scenes/{id}` and `add_tags`, as the change of whoever pressed the button, so the plugin needs no permission for it and it can be undone. It tells
  the plugin after that. Undo is the other way round. A scene whose tags were changed since keeps them, and the page says so.
- The page leaves out scenes that have the tag by now, and says nothing of how sure the plugin is.
- Each tag right below the one it is for has a button as well, at most four and the most used first: whoever sees a red kite needn't settle for a kite. A press adds only the tag on the button. For the plugin all are `added`.
- With `added`, someone can look again at what got the tag and say which kind it is. The first tag stays, and the plugin isn't told.
- With `more`, a find says in `more` whether it can go on after all were looked at. When that makes sense is for the plugin to say.
- A rejection is about the suggestion. One picture can't show that something is nowhere in a video.

## How it works

1. The page's description is a file beside the manifest. It is checked when the plugin is found.
2. A client asks for the page with its values. Alcova answers the sources and returns finished blocks.
3. On a press the client sends the action, the thing and the values, and gets new values and blocks back.

- **The server keeps no session.** Values are the client's, and go in its address, so Back works and a page can be kept.
  A frame is kept as its scene and time, which stay right when a video is indexed again.
- **The rules on what a person may see are Alcova's,** as for everything else. A source answers as that person.
- **The plugin isn't told** what someone looks for. It learns only answers, and only with that permission.
- **Each source fails alone.** Its block says so, and the rest stays. Old results stay until new ones are here.
- Limits: 8 pages, 4 sources, 10 values, 10 blocks in each part, 24 things at a time with more on asking.

### When a plugin has to answer itself

Alcova's own sources come first: scenes by filter, moments by filter, visual search, and results the plugin kept earlier.
They need no program, so they answer at once, also when the machine with the graphics card sleeps.

Later a source can be `{"ask": "plugin"}`: the plugin's program gets the values and returns the same kinds of things. This is
the one exception to "no page waits for a plugin", with rules of its own: only that block waits, it says what it is waiting
for, there is a time limit, and it can be cancelled. The permission says that the plugin sees these values.

## Clients of different ages

A TV app is updated less often than the server. So:

- **A client says which blocks and shapes it can draw.** The server gives it only those.
- **Every block has something simpler to become**, down to blocks that every client has: `moments` become `scenes`, a map
  becomes groups of names, rows along a video become a list with times. This is Alcova's work, not the plugin's.
- **A shape a client doesn't know** becomes `read`, with its parts below each other. One that saves answers doesn't: half an
  answer would be a wrong one, so the client says to open the page on another device.
- **A plugin says which version it needs.** An older Alcova says so instead of showing half a page.

## Does it reach far enough?

Tried on paper with pages that exist elsewhere or were asked for:

| Page | Shape | New blocks | Fits |
|---|---|---|---|
| More like this, with more and less | `explore` | `moments`, `chosen`, `filter` | Yes |
| Missing moments of a tag: yes or no to each | `review` | `question` | Yes |
| Which of two do you prefer | `compare` | None beyond `question` | Yes |
| A deck of new releases to swipe | `review` | Things that aren't in the library | Yes |
| Rows of what a model saw along a video | `watch` | `rows`, as the tracks now | Yes |
| Map of performers or scenes | `explore` | `map` | Yes. On a TV it moves from group to group |
| Drawing boxes on a frame | None | | No |
| A game, or a chart nobody thought of | None | | No |

The last two are the price. The way out is a new block when others can use it too. A program with an interface entirely of
its own is better off as a site that uses the [API](api.md) with a key, as any other program.

## Why not the plugin's own web page?

A sealed-off frame with the plugin's own scripts would allow anything, and is quicker to begin with. But:

- A native TV or phone app would have to show a website in it, with a remote it wasn't made for.
- Theme, SFW mode, languages, screen readers and arrow keys would be up to each plugin.
- What the script reads it could also send elsewhere, unless the frame is closed off very carefully.
- Alcova could never change such a page again, and would be blamed for it.

## Checking it

- **One set of made-up pages** for every shape and block, as JSON with the expected answers. The web app and later apps are
  tested with the same files.
- On every kind of client a test reaches every action with that client's own means: arrows and OK on a TV, touch on a phone.
- It fits without scrolling sideways, and everything that was asked for shows, simpler or not.
- **Two plugins that have nothing in common** are built for each step. If one needs a special case in Alcova, the step is wrong.

## Steps

| | Alcova gets | Tried with |
|---|---|---|
| 1, built | Actions in the player and on moments, `explore`, values, and the blocks `moments`, `chosen` and `filter`; sources for scenes and visual search | "More like this", and "Not seen for long", which has no pictures to compare |
| 2, in part | `review`, with answers a plugin keeps itself. Not yet: `compare`, and proposals Alcova carries out | Sorting pictures, and where parts begin |
| 3 | Sources a plugin's program answers | Searching with words, if a model can |
| 4 | `watch` and `map` | What Auto Seek and Curator need |
