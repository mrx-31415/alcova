# Lists of scenes made by plugins

A plugin can work out what a person may want to watch, as lists with reasons on the page *For you*, which then takes the plugin's name. It does this in the
background, and only for people who asked for it. Without such a plugin, or without asking, *For you* keeps its simple
order from favourites and ratings.

## Two times yes

An administrator turns the plugin on under Settings, Plugins. That alone gives it nothing about anyone. Each person then
says yes for themselves on *For you*, and nobody can do it for them. Taking it back deletes their lists and the folder
the plugin kept about them. A yes is for one plugin: another one asks again.

## The manifest and the job

```toml
adds = ["recommendations"]
reads = ["person.library"]
```

It speaks the [worker protocol](plugin-media.md):

```json
{"type":"start","job":"job-7","input":{"kind":"recommendations","at":1700000000,"library":"/abs/out/job-7/library.sqlite","store":"/abs/store/person-3/","out":"/abs/out/job-7/"},"settings":{}}
{"type":"progress","job":"job-7","done":0.4}
{"type":"result","job":"job-7","file":"lists.json"}
```

`store` is a folder for this person alone, kept between jobs. `library` is a SQLite database made for this job and
deleted after it. Such a plugin runs on this server only: what people watched isn't sent to worker machines.

## What the plugin gets

Only scenes this person sees now, and only their own history, ratings and favourites. There are no other people in it, no
files, folders or paths, and no names that are only on scenes hidden from them.

| Table | Columns |
|---|---|
| `about` | `format` (1), `at` |
| `scenes` | `id, title, details, date, studio_id, organized, created_at, playable, duration, width, height, bit_rate, rating, favorite, watched` (seconds) |
| `performers` | `id, name, gender, birthdate, country, ethnicity, eye_color, hair_color, height_cm, weight_kg, measurements, breast_type, tattoos, piercings, rating, favorite` |
| `studios` | `id, name, parent_id, rating, favorite` |
| `tags` | `id, name, category, category_group, category_service, category_id, rating, favorite` |
| `tag_parents`, `tag_ids` | `tag_id, parent_id` and `tag_id, service, id`, the tag's IDs at public databases |
| `scene_performers`, `scene_tags` | `scene_id` with `performer_id` or `tag_id` |
| `moments`, `moment_tags` | `id, scene_id, seconds, end_seconds, tag_id` and `moment_id, tag_id` |
| `stash_ids` | `kind` (`scene`, `performer`, `studio` or `tag`), `stash_id`, `item`: what things were called in the Stash they came from. With more than one Stash, the one most came from |
| `history` | `scene_id, what` (`play` or `o`), `at` |

Times are seconds since 1970, ratings 1–100. A plugin should refuse a `format` it doesn't know.

## What comes back

```json
{"lanes":[{"id":"best-bets","name":"Best bets","about":"The strongest matches","scenes":[{"id":12,"reasons":[{"why":"performer","id":5}]}]}]}
```

| Part | Rule |
|---|---|
| Lists | 1–12, at most 500 scenes in each, none twice. The file is at most 8 MB |
| `id`, `name`, `about` | Lowercase letters, digits and dashes; 1–40 characters; at most 140 characters |
| `reasons` | At most 5, the strongest first. Pages show three |
| `why` | `performer`, `studio`, `tag`: it has this one. `like_performer`, `like_scene`: it is like this one. `liked_before`: the person liked the scene itself |

One mistake fails the whole answer, and the lists before it stay. Every time lists are shown, Alcova leaves out scenes the
person can't see now, scenes without a file, scenes played since the lists were made, and reasons about anything hidden. While no list has a
scene, as for someone who just started, *For you* keeps its simple order.

The file may also have `pages`: [pages of the plugin's own](plugin-pages.md), if it asked to add them.

## What a person can bring

People may have answered things elsewhere, such as in the same plugin for Stash. A plugin can ask for that as one file:

```toml
[brings]
name = "Your answers from Stash"
about = "In Stash, open the plugin's page Backups and save your answers. Then choose that file here."
field = "lister_answers"
```

A person who has lists from it, in a library that came from a Stash, is offered to choose the file on *For you*. It is
a JSON object of at most 20 MB that has `field`; Alcova refuses any other at once. It is put in the person's own folder
as `store/brought.json`, new lists are made right away, and it is there for every job after that. When they take it back
or choose another, it is gone or replaced before the next job. A plugin only reads it.

In `lists.json`, `"brought":{"used":1200,"missing":3}` says how many answers it could use and how many are about things
that aren't here. *For you* shows both. A plugin with `[brings]` needs a version of Alcova that knows it: older ones refuse
the manifest.

## When

The first lists are made at once. After that Alcova looks every half minute whether the person's history, ratings or
favourites or the library changed. New lists are made after three quiet minutes, not while a video plays, and at most
every half hour. Without any quiet it waits no longer than half an hour. After a failure with nothing new to try, it
waits six hours.

## Speed

No page waits for the plugin. The lists are read once and kept in memory until something changes. A plugin has two hours
for a job, must say something at least every minute, and is stopped when its person or an administrator turns it off.
