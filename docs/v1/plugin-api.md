# Plugins with an API of their own

How a plugin can answer requests of its own, keep what they are about, and show up in the server's OpenAPI description.
**The first part is built**; what isn't yet says so. The tag trainer is the case it is tried on: it goes into Alcova as a
whole, as one plugin.

## The idea

**The plugin owns its requests and its data. Alcova is the door.**

A plugin says which requests it answers and what goes in and out. Alcova signs people in, checks every request and answer,
and passes them on. The plugin opens no port, gets no key and never sees a cookie. Its own pages use the same requests, so
what can be done on a page can be done by a script.

## What a plugin declares

```toml
adds = ["api"]
reads = []
api = "api.json"
serve = "serve"
store = "100 MB"
```

`serve` is a program in the plugin's folder. Other jobs of the plugin, if it has any, keep their `command`. The example is in
[server/fixtures/apis/scene-notes](../../server/fixtures/apis/scene-notes): a small Python program that keeps notes on scenes.

`api.json` is a small part of OpenAPI, so there is no new format to learn:

```json
{
  "save-rating": {
    "summary": "Save what is in one frame",
    "for": "editors",
    "in": {"type": "object", "required": ["request", "scene", "at", "says"], "properties": {
      "request": {"type": "string", "maxLength": 64},
      "scene": {"type": "integer", "format": "scene"},
      "at": {"type": "number"},
      "says": {"type": "object", "additionalProperties": {"enum": ["yes", "no", "unsure"]}}}},
    "out": {"type": "object", "properties": {"receipt": {"type": "string"}}}
  },
  "next-frame": {"summary": "What to look at next", "for": "editors", "reads": true, "in": {}, "out": {}}
}
```

| Part | Means |
|---|---|
| Name | 1 to 40 lowercase letters, digits and dashes. Becomes `POST /plugins/{plugin}/api/{name}` |
| `for` | `everyone`, `editors` or `administrators` |
| `reads` | It changes nothing, so a key that only reads may ask it |
| `in`, `out` | Objects, described with a part of JSON Schema: `type`, `properties`, `required`, `additionalProperties`, `items`, `enum`, and least and most lengths and values. Anything else is refused, as nobody would check it. A field that isn't described isn't let through |
| `format` | `scene` or `moment`, on an integer: it is the number of one of Alcova's. Others later |

**In the description.** `/api/v1/openapi.json` of a server lists the requests you may ask of the plugins that are on, with
their fields, under the plugin's name. So does the API page, at `/api`. Anyone can read the description, but this part
is only for someone who is signed in, as which plugins there are is nobody else's business. The file in this repository has
only Alcova's own.

## How a request goes

1. Alcova checks who asks, whether the plugin is on, whether they may, and the input against `in`.
2. Every `format` is checked: a scene this person can't see is a 404, as everywhere.
3. The plugin's program gets one line and answers with one:

```json
{"type":"request","id":"r-41","name":"notes","person":"p-5f0c2a9e41d7b386","input":{"scene":77}}
{"type":"answer","id":"r-41","output":{"notes":[{"note":4,"scene":77,"text":"The kite scene"}]}}
```

4. The answer is checked against `out`. What this person can't see is left out of lists. Anywhere else it makes the whole
   answer a 404.

`person` is a name for this plugin only, and stays the same. It isn't Alcova's own number, as that can be given to someone
else after a person is removed.

**The program** says `{"type":"ready","protocol":1}` when it starts, and is told where to keep things and its settings:
`{"type":"serve","store":"/abs/store","settings":{}}`. It starts at the first request, or before it when
someone opens the menu (`POST /plugins/{id}/start`), and stops after five quiet minutes: its input ends, and it has two
seconds to finish. It may answer several requests at once and in any order, by their `id`.
Besides
`answer` it can say:

```json
{"type":"refused","id":"r-41","message":"A note needs words"}
{"type":"missing","id":"r-41"}
```

The person reads the first, and the second is a 404. A program that says anything else is stopped. After four starts in a
minute it rests until the minute is over.

**Asking Alcova.** With `reads = ["visual.frames"]` the program may ask about the frames in the
[visual index](visual-index.md) while it answers someone. It gets what that person would get:

```json
{"type":"ask","id":"a-1","for":"r-41","of":"visual.search","input":{"profile":1,"queries":[{"name":"a","vector":[]}]}}
{"type":"told","id":"a-1","output":{"compared":812,"exact":true,"results":[]}}
{"type":"told","id":"a-2","error":{"code":"too_late","message":"That request is over"}}
```

| `of` | Takes | Gives |
|---|---|---|
| `visual.now` | | `profile`, the model to use, or `null` while nothing is indexed. `scope`, a word that changes when this person gets to see other libraries |
| `visual.search` | As `POST /visual/search` | As that |
| `visual.sample` | `profile`, `exclude`, `limit` up to 100, `views` up to 5, `filter` as for scenes | `scenes`, others each time, each with `scene` and `frames` spread over it: `id` and `seconds`. With a `filter`, `filtered` is true: an older Alcova refuses it |
| `visual.at` | `profile`, and up to 1,000 `times` with `scene` and `at` | `frames`, in that order: `id`, `seconds` and `vector` in base64 of the frame nearest to each time, or `null` |
| `visual.exact` | the same as `visual.at`, and `make` | `offered`, `pending`, and `frames` in that order: `seconds` and `vector` of exactly that moment, `{"pending": true}` while it is made, `{"problem": …}`, or `null` for a scene this person can't see |

`visual.exact` makes what isn't there yet, so ask again later: `exact` in `visual.now` is how many there are, and changes when more come. With `"make": false` it only gives what is there, and `null` for the rest: use that
when someone only looks at a page, so that it doesn't start work they stopped. `seconds` is when the picture
at that moment begins. Go by the time that was asked for, not by this one. It is `null` in `visual.now`, and `offered` is false, when the plugin that made the index doesn't
[make exact moments](visual-index.md#exact-moments).

With `reads = ["tags"]` it may ask `tags.tree`, with `{}`. That gives `tags`, those this person can see, each with `id`, `name` and `parents`, the ids
of what it is right under. `mark` changes when any of it does. Tags can be in a circle.
`was` has the ids of tags that were merged into it, if any. Undoing that takes them out again, so go by it each time rather than keep it.

With `reads = ["vision.answers"]` it may ask `vision.ask` whether something is in pictures. Another plugin with a [vision model](#a-vision-model) looks at them.

```json
{"question": "Someone wears a red hat", "scenes": [{"scene": 812, "at": [10.5, 62]}, {"scene": 77, "at": [5]}]}
{"scenes": [{"scene": 812, "state": "yes", "at": 62}, {"scene": 77, "state": "waiting"}], "left": 1, "moving": true, "model": "5f0c2a9e41d7b386"}
```

- It takes a question of up to 1,000 characters and up to 48 scenes with 1 to 3 times each. It answers at once with what is known: `yes`, `no`,
  `unsure`, `waiting` or `failed`. A scene is a `yes` as soon as one picture is, with its time. Ask again, such as every two seconds, while `left` isn't 0.
- What is asked last is all this person wants from this plugin. Everything else that waits is dropped, and so is all of it a minute after the last
  question. No scenes is how to stop. What someone waits for goes before indexing.
- With `"scores": true` each scene that was looked at also has `scores`, one for each of its times: how sure the model is, higher for a clearer yes.
  A plugin with answers of its own can find out above which score the model tends to be right. It is `null` where the model gave none. What a number means
  differs between models. `model` changes with the model, its plugin's version and its settings: keep it with a score.
- `moving` is false when nothing was looked at for two minutes, such as when the machine with the model is off. Indexing goes on then.
- The same is never looked at twice, until the video, the model's plugin or its settings change. What failed is tried again after ten minutes.
- `"background": true` is for a long list that can wait, such as to sort a library. It takes up to 500 scenes, is kept beside what the person waits for,
  and for ten minutes after it was last asked. Ask again every half a minute or so, and send the next scenes when `left` is 0. It goes after all
  other work, so `moving` can be false for hours. No scenes and `"background": true` stops only this.
- `no_model` says that no plugin with a model is on.

- `id` is the program's own, and `for` is the request it answers. Until 30 seconds after its answer it may still ask, such as to
  learn from what was said. After that, or for a request there wasn't, it is `too_late`.
- `visual.at` gives the nearest frame, however far. There can be a cut between, so compare `seconds` with the time.
- What this person may see is looked up at each question, not when the request came in. A profile they see nothing of is a
  `not_found` in a search, and empty in a sample.
- At most 4 questions at once. One more is `busy`. The time they take counts for the answer's ten seconds.

### Examples of tags

A plugin that reads `tags.examples` may ask for the pictures that show what a tag means, as far as the person it answers can see them:

```json
{"type":"ask","id":"q-5","for":"r-9","of":"tags.examples","input":{"tags":[12]}}
{"type":"told","id":"q-5","output":{"tags":[{"id":12,"examples":[{"id":3,"picture":"9e10…","shows":true,"note":null,"scene":7,"seconds":61.5}]}]}}
```

- `shows: false` marks a picture that is easily taken for the tag, and isn't it.
- `scene` and `seconds` say where it is from. `visual.at` gives the closest vector of that time, and `/scenes/{id}/frame` the picture.
  Both are null for a picture someone gave: it has no vector yet.
- A tag this person can't see is left out. At most 200 tags at once.

### Scenes from the same studios

A plugin that learns from pictures has to check itself on studios it didn't learn from, or it only learns how a studio's videos look.
With `reads = ["scene.groups"]` it may ask `scene.groups`, with `{}`:

```json
{"groups": [{"group": 4, "scenes": [77, 812]}, {"group": 9, "scenes": [5]}], "without": [31]}
```

- A studio and all that is under it are one group. The number says nothing else, and names aren't told.
- `without` has the scenes without a studio. They may be from any.
- Only scenes this person can see. A scene gets another group when its studio changes, so keep what you decided about a scene.

### A vision model

A plugin with `adds = ["picture-answers"]` and `reads = ["scene.pictures"]` holds a model and answers. One is on at a time. Which model it uses is a
setting with `[choices]`, and it runs where the administrator says: here, or on [worker machines](workers.md). It gets jobs as in [plugin media](plugin-media.md):

```json
{"type":"start","job":"job-7","input":{"kind":"picture-answers","question":"Someone wears a red hat","pictures":["picture-0","picture-1"],"picture-0":"/abs/a.jpg","picture-1":"/abs/b.jpg","out":"/abs/out","store":"/abs/store"},"settings":{"model":"Small"}}
{"type":"result","job":"job-7","answers":[{"picture":"picture-0","says":"no"},{"picture":"picture-1","says":"yes"}]}
```

- Each picture is a JPEG whose longest side is at most 1,024. It never gets the video, the scene or who asks.
- It answers about every picture in their order, and stops after the first `yes`. Anything else is refused.
- With `"scores": true` in its input it goes on after a `yes`, and adds a `score` to each answer: a number that is higher the surer it is of a yes,
  such as the difference between what it gives for yes and for no.
- What is asked in the background comes with up to 24 pictures of several scenes. `groups` has the names of the pictures again, a list for each scene, in the
  same order: `[["picture-0"],["picture-1","picture-2"]]`. A first `yes` then ends only its own group, and `answers` stays one list. Without `groups` all are of one scene.
- Answers are kept by the hash of the question for 180 days, and go when the plugin is removed. They are no ratings, and Alcova uses them for nothing else.

**What takes long, not built yet.** An answer has ten seconds. For more, such as training or a model on another computer,
the program starts a job of the plugin and answers at once with its number. `GET /plugins/{plugin}/jobs/{job}` tells how far
it is.

| Limit | |
|---|---|
| Requests of a plugin | 40 |
| In and out | 1 MB of JSON each. No pages, scripts or files: pictures are Alcova's own, by frame |
| At once | 8 for a plugin, the rest wait up to ten seconds |

## What it keeps

The program has a folder of its own on the server, `store`, and keeps there what it likes, such as an SQLite database.
Jobs on [other computers](workers.md) don't have it: they get what they need as input, and give back a result.
The size in the manifest is what the plugin says it needs. Alcova shows it, and doesn't stop a program that keeps more.

Until now a plugin's store could always be made again. With ratings in it that is no longer so:

- **It is copied** before the program starts, if the last copy is a day old or another version starts, and something
  changed. The last five stay in `plugin-copies/<plugin>/` in Alcova's data folder. Alcova doesn't put one back by itself:
  turn the plugin off and copy the files into its `store`.
- **Turning the plugin off** keeps it. Its requests are a 404, its pages and buttons go, and no job starts.
- **Removing the plugin** leaves a last copy there. Without one, it isn't removed.
- **When a person is removed,** the plugin isn't told yet, and what it kept of them stays under a name nobody has any more.

A backup of Alcova's data folder has all of this in it.

## What Alcova can't promise

A plugin's program runs as the server does. What it may ask is limited, but nothing stops a bad program from reading a
file itself. So turning on such a plugin says so plainly, as for other plugins with a program.

A request may come twice, when an answer was lost. The plugin has to keep its `request` and give the same answer again. The
example shows how.

## Pages use the same requests

For [interactive pages](https://github.com/mrx-31415/alcova/pull/260) this adds one source and one action:

- `{"ask": "plugin", "name": "next-frame"}` fills a block.
- `{"do": "ask", "name": "save-rating"}` is what a button does. It never goes in the page's address, so Back can't repeat it.

Two more parts are general, and the trainer needs them:

- **`review`**: one thing at a time, with choices in groups, several at once, save, skip and undo. The next few pictures are
  loaded ahead. A client that can't draw it says to open the page on another device, as half an answer would be a wrong one.
- **`manage`**: a list with search, and a form to add, change, join and remove. The form comes from the request's `in`.
  This is how classes are kept, and as well presets, watch lists or rules of other plugins.

## The trainer, step by step

There is one way in from the start: its page in the menu, and "Train this tag" on a tag. The old app stays as it is until
the step that replaces a part of it is there.

| | Alcova gets | The trainer can | Also tried with |
|---|---|---|---|
| 1, built | Requests, the description, the store and its copies | Save, undo and list ratings by script | A plugin that keeps notes on scenes |
| 2 | `review` | Rate made-up pictures on every kind of client | Checking chapter boundaries |
| 3 | Actions on tags, a search from the closest frame to a time | Rate the library, one tag at a time, in an order that learns | Example search |
| 4 | `manage` | Keep classes, their parents, descriptions and groups | Presets |
| 5 | Vectors of one exact time on request | Take over old ratings at their own time, train as a job | |
| 6 | Picking many in a grid, a box on a picture | Rate many at once, draw boxes | Choosing covers |
| 7 | | Suggestions of a language model, as a job | |

Ratings are each person's own. A model learns only from its person's ratings, so it can't tell about scenes they can't see.

**A rating says something about each choice** (`yes`, `no`, `unsure`), and nothing about those that weren't mentioned.
"Sheer stockings" is one choice, shown in the group "Sheer", so material and garment can't be mixed up.

## Checking it

- One made-up plugin answers right, wrong, late, twice and not at all, and crashes halfway.
- Two people who see different libraries: neither gets a thing or a count of the other's, by any request.
- The description with plugins is valid OpenAPI, and a client made from it works.
- Turned off in the middle of a review: nothing more is saved, and all is there again when it is turned on.
- If a step needs something only the trainer would use, that step is wrong.
