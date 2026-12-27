# Plugins with an API of their own

**Design, nothing is built.** How a plugin can answer requests of its own, keep what they are about, and show up in the
server's OpenAPI description. The tag trainer is the case it is tried on: it goes into Alcova as a whole, as one plugin.

## The idea

**The plugin owns its requests and its data. Alcova is the door.**

A plugin says which requests it answers and what goes in and out. Alcova signs people in, checks every request and answer,
and passes them on. The plugin opens no port, gets no key and never sees a cookie. Its own pages use the same requests, so
what can be done on a page can be done by a script.

## What a plugin declares

```toml
adds = ["api", "screens"]
api = "api.json"
serve = ["python", "serve.py"]
asks = ["visual.search", "visual.vectors", "scenes.query"]
store = "2 GB"
```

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
| Name | Becomes `POST /plugins/{plugin}/api/{name}` |
| `for` | `everyone`, `editors` or `administrators` |
| `reads` | It changes nothing, so a key that only reads may ask it |
| `in`, `out` | JSON Schema: types, required, enum, lengths and limits. No references to other files |
| `format` | `scene`, `performer`, `tag`, `studio`, `moment` or `frame`: a number or name of Alcova's |

**In the description.** `/api/v1/openapi.json` of a server lists the requests of the plugins that are on, with their fields,
under the plugin's name. Anyone can read the description now, also without signing in. This part is only for someone who is signed in, as which
plugins there are is nobody else's business. The file in this repository has only Alcova's own.

## How a request goes

1. Alcova checks who asks, whether the plugin is on, whether they may, and the input against `in`.
2. Every `format` is checked: a scene this person can't see is a 404, as everywhere.
3. The plugin's program gets one line and answers with one:

```json
{"type":"request","id":"r-41","name":"next-frame","person":"p-3","input":{}}
{"type":"answer","id":"r-41","output":{"scene":77,"at":124.5}}
```

4. The answer is checked against `out`. A thing this person can't see makes it an error, never a leak.

`person` is a name for this plugin only, and stays the same. The program starts at the first request, stays while it is used
and stops after ten quiet minutes. It answers several requests at once, by their `id`.

**Asking Alcova.** While it answers, the program may ask back what is in `asks`, and gets what this person would get:

```json
{"type":"ask","id":"r-41","of":"visual.search","input":{"profile":1,"queries":[{"name":"a","vector":[]}]}}
```

**What takes long.** An answer has ten seconds. For more, such as training or a model on another computer, the program starts
a job of the plugin and answers at once with its number. `GET /plugins/{plugin}/jobs/{job}` tells how far it is.

| Limit | |
|---|---|
| Requests of a plugin | 40 |
| In and out | 1 MB of JSON each. No pages, scripts or files: pictures are Alcova's own, by frame |
| At once | 8 for a plugin, the rest wait |

## What it keeps

The program has a folder of its own on the server, `store`, and keeps there what it likes, such as an SQLite database.
Jobs on [other computers](workers.md) don't have it: they get what they need as input, and give back a result.

Until now a plugin's store could always be made again. With ratings in it that is no longer so:

- **It is copied once a day,** and the last few copies stay, unless the manifest calls it a cache. Alcova copies only its own
  database now, before an update that changes it, so this is new. The files are named in the guide for making backups.
- **Turning the plugin off** keeps it. Its requests are a 404, its pages and buttons go, and no job starts.
- **Removing the plugin** says how much is in it and offers it as a file first.
- **An update** starts the new program on the old store. It is copied before, and put back if the program doesn't start.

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
| 1 | Requests, the description, the store and its copies | Save, undo and list ratings by script | A plugin that keeps notes on scenes |
| 2 | `review` | Rate made-up pictures on every kind of client | Checking chapter boundaries |
| 3 | Actions on tags, a search from the closest frame to a time | Rate the library, one tag at a time, in an order that learns | More like this |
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
