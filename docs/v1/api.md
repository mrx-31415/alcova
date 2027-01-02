# Version 1: the API

Everything the web app does goes through `/api/v1`, so phones, TVs, scripts and plugins can do the same.
The server is the only place with rules. The description (OpenAPI) is generated from the code, and the web
app's types are generated from that.

**Built so far:** [openapi.json](openapi.json), which a test keeps equal to the server. Each server shows it at `/api`, where every
request can be tried on your own library. What is below and not in there is still to come.

See the [Stash filter coverage matrix](stash-filter-matrix.md) for diagnostic query and saved-filter parity.

## Rules for every request
- **Who:** a session cookie, or `Authorization: Bearer` with an API key, an app's token or a plugin's key. When sign-in is
  off, a request without either is the one person there is. Keys are never accepted in an address.
- **Other websites are refused:** a change needs a matching `Origin`, or none together with a key, and the
  `Host` must be one the server knows. An app has no `Origin`, so it may leave it out when it signs in.
- **What they can't see doesn't exist:** it gives 404, never 403, and no count includes it.
- **Errors** look the same everywhere: `{"error": {"code": "not_found", "message": "…", "field": null}}`.
  Codes are stable. Messages are for people.
- **Changes** send only the fields that change. `null` empties a field. The source is filled in by the server.
- **Conflicts:** items have a `version`. Sending it back with a change gives 409 if someone was faster.
- **Within version 1** fields and endpoints are only added. Clients ignore what they don't know.

## Sign-in and people
| | |
|---|---|
| `GET /me` | Who am I, what may I do, my settings. The first request of every client |
| `PATCH /me` | Own name, password, settings |
| `POST /sessions`, `DELETE /sessions/{id}` | Sign in, sign out; `GET` lists my devices |
| `POST /sessions/app` | Sign in an app: name, password and what the device is called. The answer has a token instead of a cookie |
| `POST /pairings`, `POST /pairings/{code}/confirm` | A TV asks for a code, a phone confirms it. `GET /pairings/{code}` says which device it is |
| `POST /pairings/claim` | The TV asks every few seconds whether it was confirmed, and gets its token once. A code works for ten minutes |
| `/me/keys` | My API keys. The key itself is in the answer once |
| `/people`, `/libraries` | Administrators only: people, folders, and who sees what |

## The library
`{items}` is `scenes`, `performers`, `studios`, `tags` or `markers`.

| | |
|---|---|
| `POST /{items}/query` | Filter, search, sort, page. Changes nothing |
| `POST /{items}/facets` | Counts for tags, performers, studios and collections within a query. The condition `collections` takes the ids; `is_null` finds what is in none |
| `POST /scenes/places` | Where each month, letter, rating or ten minutes begins in the order of a query, to load the list from there |
| `POST /scenes/folders`, `POST /moments/folders` | Folders within a query, each counted with what is below it. The `id` goes in the condition `folder`: the number of the library's folder and the path in it, such as `2/films/new`. Only folders with something the person may see, and never where they are on the server |
| `GET /{items}/{id}` | Everything about one |
| `POST /{items}`, `PATCH`, `DELETE` | Make, change, remove. Removing a scene never removes its files |
| `POST /{items}/edit` | Change many: ids, or a query with exceptions. Answers which changed |
| `POST /{items}/merge` | Two performers that are the same person |
| `GET /search?q=` | Search everything as you type: the best few scenes, performers, tags and studios, by name or alias |

A query is a tree, and also what a saved filter stores:

```json
{"filter": {"all": [
    {"field": "tags", "op": "any", "value": [12], "children": true},
    {"field": "age_at_scene", "op": "between", "value": [30, 40]},
    {"not": {"field": "my.rating", "op": "lt", "value": 60}}]},
 "q": "beach", "sort": "date", "desc": true, "offset": 0, "limit": 60}
```

- `my.` marks personal fields (`my.rating`, `my.favorite`, `my.plays`, `my.last_played`). They always mean
  the person asking; no request can name someone else.
- `lookup` is how far looking up a scene got, and `lookup:` with a service's address the same at that one:
  `{"field": "lookup:https://stashdb.org/graphql", "op": "any", "value": ["nothing"]}`. `waiting` is a match someone has to
  look at, `linked` tied to it, `nothing` that it was asked and knew nothing of the file, and `unknown` that Alcova doesn't
  know of a lookup. Each scene is in one of them. Filtering asks no service anything. Only those who may edit can ask for
  it, and `GET /fields` lists the services there are for them.
- `my.watched` is all the seconds you watched a scene, `my.watched_part` the same in percent of its length (200 is twice),
  and `my.unfinished` whether there is somewhere to go on. A scene you never opened has no `my.watched`, so `is_null`
  finds it; one you only opened has 0. Stopped part-way without a play:
  `{"all": [{"field": "my.unfinished", "op": "eq", "value": true}, {"field": "my.plays", "op": "eq", "value": 0}]}`.
- Several values mean any of them. "All of these" is one condition per value, and leaving something out is `not`.
  Counts for a list where any is enough leave out what is already chosen in that list.
- **One performer who fits everything** is one condition: `{"performer": {"age": ["", 29], "cm": [176, ""],
  "cup": [4, ""], "hips": [38, ""], "in": {"type": ["Natural"]}, "out": {}}}`. Age means the age in that scene, cup is
  a step (AA is 0, D is 4) and hips are in inches. Two separate conditions could be met by two people.
- `duplicate` is whether another file you can see has the same `oshash` or `md5` and the same size. Looking alike is
  another matter: see `/duplicates`. `fingerprint` and `looks` are whether the file, and its pictures, have one.
- The interface makes sets joined by "or", each with everything in it required: `{"any": [{"all": […]}, {"all": […]}]}`.
  Any other tree is allowed here, also ones the interface can't show.
- On performers: `age`, `height`, `breasts`, `butt`, `shape` (worked out), `height_cm`, `bust`, `cup`, `waist`, `hips`, `country`, `scenes` and more.
- A custom field is a condition too, as `custom:` and its name: `{"field": "custom:shelf", "op": "gte", "value": 4}`, for
  scenes and moments. `contains` and `eq` compare text without capitals, `gt`, `gte`, `lt`, `lte`, `between` and `eq`
  with a number only numbers, and `is_null` finds those without it. A name nobody uses finds nothing and is no mistake.
  `POST /performers/query` takes the same as `custom`: a list of `field` (without `custom:`), `op`, `value` and `not`.
- `GET /fields` lists scene fields, their operand kinds, supported operations and whether they can be
  sorted. Moments accept the same fields and use their own tags for `tags`; `scene.tags` are those of the scene they are in. The table below lists the
  additional moment fields. Performers have a separate query interface.
- For `contains` and text `eq`, send a string. `details` supports `contains` and `is_null`.
  `path` supports `contains` and `eq` on the path relative to the library root. Use `file.is_null`
  (field `file`, operation `is_null`) to find missing or unattached files.
- For `any`, send a list of integer database IDs for `id`, `tags`, `performers` and `studio`,
  or a list of service addresses for `services`. `performers.tags` are the tags of the performers, not of
  the scene. Tag and studio conditions can include descendants
  with `"children": true`. `is_null` takes no operand.
- For comparisons, send JSON numbers for `number` and Unix seconds for `time`. For `date`, send a
  string such as `"2024-05-01"` or `"2024"`, or its numeric form `20240501` or `20240000`.
  Missing month and day parts compare as zero. For `yesno`, send `true` or `false` (equivalent
  to `1` or `0`). `between` takes two inclusive bounds as an array.
- A page says `total` and the library's `revision`. If that changes while scrolling, reload what is visible.

## Personal
| | |
|---|---|
| `PUT /me/ratings/{kind}/{id}`, `PUT /me/favorites/{kind}/{id}` | A rating is 1 to 100, shown as out of 10 with one decimal, so 73 is 7.3. `DELETE` takes it away |
| `POST /me/sparks`, `DELETE /me/sparks/{id}`, `GET /me/sparks?scene=1` | I liked this, just now: a scene, with where the video was, or a performer. As many as I like, each with its own `request`, so sending one again counts once. They never go to Stash |
| `GET /me/sparks/places?scene=1` or `?performer=1`, `GET /me/sparks/{id}/picture` and `/clip` | Where my sparks are, those close together as one place, with a picture and a few seconds of it. They are made soon after a spark is given |
| `PUT /me/sparks/whose` | Who in the scene some of them were for. Until someone is named, they count for everyone in it |
| `GET`, `POST /me/picks`, `DELETE /me/picks/{id}` | Which of two performers, studios or tags I would rather see more of, for [plugins to learn from](plugin-picks.md). `DELETE /me/picks?kind=tag` takes all of a kind back |
| `GET /me/pairs?kind=performer`, `POST /me/pairs/skip` | What to choose between next, made ahead by plugins, and "not now" for 30 days |
| `POST /me/pairs/from`, `POST /me/pairs/show` | Who I can be asked about, such as only favourites, with what I picked between already, and what is needed to show pairs a page [chose itself](plugin-picks.md#modes) |
| `GET /me/ladder?kind=performer` | Where everyone stands by my picks, best first, with the results of each |
| `GET /me/ladder/record?kind=performer&id=1` | Everyone this one was picked against, and how that went |
| `GET`, `POST`, `DELETE /me/ladder/ratings` | [Ratings from the ladder](plugin-picks.md#ratings-from-the-ladder): which would change, set those, and put the ones from before back |
| `GET /me/for-you` | Scenes you haven't watched, best first, at most 500, each with reasons as data: a favourite or well-rated performer, studio or tag. In parts with `offset` and `limit`; another `revision` means the order changed and earlier parts don't fit |
| `PUT /me/for-you` | Say yes or no to a plugin making lists for you. No deletes them ([lists](plugin-recommendations.md)) |
| `GET /me/pages/{plugin}/{page}` | A page a plugin made for you, as blocks to draw, with the cards of its scenes. `GET /me` lists them ([pages](plugin-pages.md)) |
| `POST /plugins/{plugin}/api/{request}` | Ask a plugin something it [answers itself](plugin-api.md). The description lists these requests once you are signed in |
| `POST /screens/{plugin}/{screen}/query` | Show an [interactive page](plugin-screens.md) of a plugin, after what was chosen and pressed |
| `POST /me/plays` | Started, position every 10 seconds, ended. A play counts after a minute or 10% of the video |
| `GET /me/history`, `GET /me/continue` | What I watched, and what I can resume |
| `/me/filters` | Personal filters by page (Moments uses `markers`). POST with `create_only: true` to avoid replacing a name, or with `id` to update one. Omit the query with an ID to change only the name. Without either, the same name is replaced. Optional `editor` keeps the editable choices alongside the query. DELETE `/me/filters/{id}` removes one. |

### Moods
A mood is a filter with a name that applies to everything that is listed, instead of to one page.

| | |
|---|---|
| `GET`, `POST /me/moods`, `PATCH`, `DELETE /me/moods/{id}` | My moods: `name`, `icon` (the name of a drawing each app has, such as `sun`), `filter` as for `/scenes/query`, and how many `scenes` fit. `current` is the one this device is in |
| `POST /me/moods/count` | How many scenes a `filter` would leave as a mood, before it is saved |
| `PUT /me/mood` | Put this device in one with `id`, or in none with `null`. `until` (Unix seconds) ends it by itself, as the web app does the next morning. It goes with the sign-in, or with a cookie while sign-in is off. A key belongs to no device, so it has no mood |

- **Lists follow it:** scenes, moments, performers, studios, tags, their counts, the filter lists, search, what to go on
  with, suggestions, and what plugins ask for someone. A tag or performer without a scene left isn't there either.
- **One thing** that is asked for by its number is shown anyway. If it isn't in the mood, the answer has the header
  `alcova-mood: outside`. A question with the header `alcova-mood: none` is answered as if no mood was on, which a page
  that makes moods needs.
- **Looking after the library** ignores it: duplicates, merging, scans, Stash, jobs and the like, and everything that
  changes something. A tag would look unused there and be deleted. `WHOLE` in `moods.rs` names them; a new list
  follows the mood unless it is added there.
- **Tags mean more in a mood.** Below a `not`, `tags` is any trace of one: on the scene, on a moment, on a performer in it,
  or found by a plugin while nobody answered (not with `guesses: false`). Elsewhere it is on the scene or a moment for
  sure. So a guess can hide a scene, but never let one in.

### Profiles
A person signs in, and a device of theirs is in one of their profiles. Personal is everything of the profile: history,
ratings, favourites, picks, moods, saved filters, settings and what plugins made for it. The name, password, devices and keys
are the person's.

| | |
|---|---|
| `GET /me/profiles` | Mine: `name` and `icon`, and `current`, the one this device is in. Also `edits`, and where `limits` is true the `limit` of each and how many `scenes` it leaves. Elsewhere that is null, whatever the profile has |
| `POST /me/profiles` | Make one. `filter` is its limit, as for `/scenes/query` and with the meaning it has in a mood; without it everything is there. With `edits` false the library can't be changed in it. `copy` brings ratings, favourites and picks along, as far as they are within the limit |
| `PATCH`, `DELETE /me/profiles/{id}` | Change or remove one. The one this device is in can't be limited or removed, and neither can the last one without a limit. Devices in a removed one open in the first without a limit |
| `PUT /me/profile` | Put this device in another one with `id`. It goes with the sign-in, or with a cookie while sign-in is off, and ends the mood |

- **Outside the limit is not found.** Unlike in a mood, one thing asked for by its number isn't there either, and no header
  says so.
- **No lock.** Every profile can be changed from every other, and the password, keys and devices are the person's in all of them.
  Only a limit is set from a profile without one, and there is no administrator within a limit or without `edits`. To keep someone
  out, make them a person of their own.
- **A limit that no longer works** shows nothing, rather than everything.

## Playing
| | |
|---|---|
| `POST /scenes/{id}/playback` | The client says what it can play; the answer is the address to use |
| `GET /media/{ticket}` | The video. A ticket is for one file and one session, and ends after a day |
| `GET /pictures/{hash}?w=` | Covers and photos; never change, so they may be kept forever |
| `GET /scenes/{id}/preview`, `/sprites` | Hover preview and timeline pictures |
| `GET /scenes/{id}/frame?at=` | A small picture of the video at that second, quick but maybe seconds off, closer with `near=true`, or with `exact=true` right there. Ask for one at a time |

Tickets let players outside the browser work without giving them a key. Pictures also need a session, and
the server checks that the person can see something that uses them.

## Collections
Scenes that belong together, in an order of their own. They are everyone's, like tags, and whoever may edit changes them.

| | |
|---|---|
| `GET /custom/{kind}` | The names of custom fields in use on `scene` or `performer`, of those you see, and whether each holds only `numbers`, an `example`, and what an administrator said about it: `label`, `about`, `hidden` |
| `PATCH /custom/{kind}` | For administrators: what a `field` is called (`label`), what it is for (`about`) and whether it is `hidden`, for everyone. Its own name stays, so filters go on working |
| `GET`, `POST /custom/{kind}/removed` | For administrators: `do` is `remove` to take `fields` off everything you see, `restore` to put them back, or `forget` to delete the values kept aside. A copy or sync from Stash doesn't bring back a field that was removed from everything |
| `GET`, `PATCH /custom/{kind}/{id}` | The custom fields of one. `fields` sets them by name: a number or text, and `null` takes one away. They keep their type, can be undone, and are never sent to Stash |
| `GET /scenes/{id}/captions` | Caption files (SRT, WebVTT) beside a scene's file, with the language their name gives |
| `GET /scenes/{id}/captions/{file}` | One of them, always as WebVTT |
| `GET /collections`, `GET /collections/{id}` | Those with a scene you see. One of them also says where you go on (`next`) |
| `GET /collections/{id}/scenes?offset=&limit=` | Its scenes, in order, as cards |
| `POST /collections` | Make one: `name`, and `scenes` or a `query` as for `/scenes/query`, whose order is kept |
| `POST /collections/{id}/add`, `/remove` | Add scenes at the end, or take them out |
| `POST /collections/{id}/move` | Give a `scene` the number `to`, counted from 1 among the scenes you see |
| `PATCH`, `DELETE /collections/{id}` | Name, description and `picture` (the cover of a scene in it), or delete it. The scenes stay |

A scene is in a collection once. Each change answers with a `run`, which `POST /runs/{id}/undo` puts back. Scenes you can't
see aren't counted or listed, and stay where they are when you change the rest. `GET /scenes/{id}` lists its `collections`.

## New scenes and services
Built. For whoever may edit; services for administrators only.

| | |
|---|---|
| `GET /new-scenes`, `GET /new-scenes/count` | What scans found, with what services say about it and who in it is new here |
| `POST /new-scenes/look-up` | Ask the services. What is certain is filled in, the rest waits |
| `POST /new-scenes/{id}/search` | Ask with other words, or a link to a scene there |
| `POST /scenes/{id}/look-up` | From a scene's page: ask the services that don't know it yet, by its file, or by words or a link. A certain match fills in what is empty at once. With `"apply": false` nothing is filled in and services that know it are asked by its id, for the editor |
| `GET /performers`, `GET /performers/{id}` | Performers with how many scenes you can see with each, sorted by scenes, name, rating, age or when added, found by any of their names, leaving out the genders in my setting `hide_genders` unless `gender` is given; and everything about one, with sizes worked out from their measurements |
| `GET /duplicates` | Files that are there more than once, side by side, for those who may edit. `kind` is `same` (the very file), `alike` (the pictures look alike, as long) or `other_length`; `differ` is how many of the 64 bits of their fingerprints may differ, 4 if left out. Only files you can see count. `keep` is the file to keep and `why` what speaks for it |
| `POST /duplicates/leave` | These files aren't duplicates, or are wanted twice: every two of `files` are left out from now on. `leave: false` brings them back, all of them without `files` |
| `GET /duplicates/extra` | Files of a scene that has the same one or a better one as well, so they can be deleted by hand. Administrators also get where they are |
| `GET /files/unreadable` | Files that can't be read, for those who may edit: the `reason` (`empty`, `cut_off`, `damaged`, `not_allowed` and so on), the message itself and when it was last tried. Forgetting failed work changes nothing here. `away` has the folders of libraries that can't be reached, whose files aren't listed |
| `POST /files/unreadable/retry` | Tries `files` again, or all of them without `files`. One that reads leaves the list |
| `GET /trash` | What was moved to the trash, with its size, and whether the setting `trash` is on. This and the four below are for administrators |
| `POST /trash` | Moves `files` that are in `/duplicates/extra` to the folder `.alcova-trash` of their library. Only with the setting `trash` on, which it isn't at first. Says for each what didn't work |
| `POST /trash/unreadable` | Moves `files` that are in `/files/unreadable` there. Each is tried again first: one that can be read after all stays, and so does one that can't be reached or opened. The answer says why. It may be the only file of its scene (`last` in `GET /trash`), which stays without a video |
| `POST /trash/restore` | Puts `files` back where they were. Nothing is ever replaced |
| `POST /trash/empty` | Deletes `files` in the trash for good, except one that can be read and whose scene has no other file any more |
| `POST /scenes/merge` | Makes one scene of several that are the same video: `into` stays, `scenes` go into it, `play` is the file it plays from now on. One run, undone with `/runs/{id}/undo`. No file is changed |
| `POST /performers/query`, `GET /performers/facets` | The list of performers filtered by anything about them: ranges for age, height, weight, bust, cup, waist, hips, scenes, my rating and the years they were active; lists for breast type, the sizes worked out from measurements, hair, eyes, ethnicity, country and tags; yes or no for tattoos, piercings, living, linked and photo. Someone of whom a value isn't known doesn't fit a range asked for. `facets` lists the values performers have, most first |
| `GET`, `PUT /stash`, `DELETE /stash/key` | The connected Stash, for administrators: its address, and its database file and blobs folder only when Alcova may read Stash's files directly. A new address is tried before it is kept, and a key that Stash refuses is not kept. The key goes in `secrets.toml` and is never shown; it can be removed. `GET` also tells how the copy goes (`waiting`, `running` with a phase and how far, `done` with what came, or `failed` with why) and `copied`, the run of the copy that is in place |
| `POST /stash/files` | Looks for Stash's database file where Stash and containers usually keep it, for a few seconds: its path, how many scenes, when it was changed last, and whether its Stash is too old. `GET /server/folders` also lists databases in a folder. For administrators |
| `POST /stash/preview` | What a copy would bring, changing nothing: how many scenes, performers, studios and tags; each of Stash's folders with the folder here and how many of a few files tried are there; tags that plugins made, which can be left out; and in plain words what stays in Stash, such as groups, galleries and saved filters that can't be asked the same way |
| `POST /stash/copy` | Copies all of Stash in the background. Without its files, Alcova asks Stash for a backup of its database (since Stash 0.31 with its pictures in the same zip; from an older one they are read one by one) and downloads it; a Stash that makes none, or whose tables are older than the move needs, is read through its web API. Stash removes the backup once it is downloaded. Each way goes through the same mapping and the same comparison of every value as the move from Stash. Folders inside a library here keep their scenes: a scene is found by its file's place, then by oshash, size and length, and only gets what it lacks. Other folders go into a new library. New items keep Stash's numbers where those are free, and every item remembers its Stash id. Starting while a copy runs, or after Stash was copied, starts nothing. The copy is one run under Changes, for administrators; `/runs/{id}/undo` takes all of it away and puts back what it filled in |
| `PUT`, `POST /stash/sync` | Keeping in step with Stash after the copy, for administrators: on or off and how often (5 minutes to a week; on and hourly after a copy), or a sync now, also when it is off. Each sync reads all of Stash the way the copy does and compares each field of what is linked with the value both last agreed on: what only Stash changed is brought here, what only Alcova changed stays, and what changed on both waits for a choice. Things are linked by their Stash id, so a rename changes the same item. New things come as in the copy; what is gone from Stash is marked and stays. Plays and Os are events: only those newer than the last sync come. A sync that finds nothing writes nothing; one that does is a run under Changes that `/runs/{id}/undo` takes back, with what it marked. Undoing the copy undoes the syncs after it and turns syncing off. A Stash that can't be read only leaves a note, and the next sync carries on. `GET /stash` tells `sync`: on, how often, how it goes now, the last one (when, how long, what changed or why it couldn't), the next, and how many choices and gone things there are |
| `GET`, `POST /stash/choices`, `GET /stash/gone` | Fields that changed both here and in Stash, each with both values in words, and keeping Alcova's or using Stash's for one. Using Stash's is a run that can be undone; either way the field isn't asked about again until one side changes it. And what was linked to Stash and is gone from it. Ratings and favourites are the copying administrator's: Stash has only one person |
| `GET`, `PUT /stash/send` | Sending what changes here back to Stash, for administrators; it needs Stash's address and key. `GET` is a dry run: what would go, each read from Stash and written nowhere (the first 200, and how many in all), each saying whether it would be sent, Stash has it already, Stash changed it too (a choice), it is gone, Stash's id now names something else, or it refers to something Stash lacks. `PUT` turns sending on, which starts a sync, or off. On, sending follows each sync: a field changed here since both last agreed is sent, and so are the owner's plays and Os since sending was turned on. A value Alcova had before the item was linked isn't sent until it changes here, or is chosen over Stash's. Each change is read from Stash just before it is written, written only while Stash has the agreed value, journaled first and read back after; a list keeps what Stash has that Alcova left behind. What was sent is one run under Changes: undoing it puts the old values back here, and the next turn sends them. A refused key, a lost answer or a server error stops a turn, and what is unsure is checked, not sent again, next time. `GET /stash` tells `sync.send`, `sync.last_send`, `sync.not_sent` and `sync.waiting`: how many changes here Stash doesn't have yet (with sending off, all since the copy). That count only compares items edited since the last send, and ratings and favourites, so a status can ask for it often |
| `GET`, `POST`, `DELETE /stash/leave` | Moving for good from Stash, for administrators. `GET` says how many previews, timelines and pictures of moments Alcova shows from Stash's `generated` folder, how large they are, and how much room the disk with Alcova's data has. `POST` does it in the background: with `files` it copies those first, except clips of moments unless `clips` is `copy`: Alcova makes its own of those in the background afterwards, and shows Stash's until then. Then it turns syncing and sending off and forgets the key. If the copying fails or `DELETE` stops it, the connection stays, and files copied so far aren't copied again. `GET /stash` tells how it goes under `leaving`, and when it was done under `left`. What each thing is called in Stash is kept: connecting the same Stash again with `PUT /stash` carries on, with syncing off until it is turned on. A library moved from Stash's database file has no connection, and can copy the same files this way when `uses_folder` says Stash's folder is set |
| `GET`, `PUT /config`, `GET /config/file` | The settings file, `config.toml` in the data folder, for administrators: as text with what is wrong with it, replaced by a whole new file (read first, refused with where the mistake is), and as a download. `PATCH /settings` writes to it too, keeping its comments, and a change made to the file elsewhere is used within a few seconds |
| `GET`, `PUT`, `DELETE /folders`, `GET /folders/sizes`, `POST /folders/without` | Where the files Alcova makes are kept, for administrators. `PUT` takes `all` or a folder for each of `previews`, `small`, `pictures`, `vectors` and `archive`, and moves the files as background work. `DELETE` stops that. `without` goes on without folders that can't be reached |
| `POST`, `GET`, `DELETE /performers/find-details` | Finds details for many performers in the background, chosen or as `query` lists them: each at the entry they are linked to, or else the only one with their name whose birthdate fits. It fills what is empty and, with `refresh`, brings up to date what came from that database before; what someone typed stays. One run, whose page lists each performer; `/runs/{id}/undo` with `performers` undoes one at a time |
| `GET /tags`, `GET /tags/{id}` | Every tag you can see, whole: other names, category and its group, its own scenes and those with the tags below it, moments, performers, and the tags right above and below. One tag adds its path from the top, its description and the services it is linked to |
| `POST /tags` | Make a tag that nothing has yet, with a `name`. Only for editors who see every library. Undo as above |
| `POST /tags/{id}/look-up` | Finds the linked entries on configured services, or searches by the tag's name and other names. Optional `words` searches instead. Returns each match's name, other names, description and category when available, using cached tag lists when possible. To save selected fields with `PATCH /tags/{id}`, use `keep_old_name` when renaming and `merge_into` to confirm a merge with the tag that has the proposed name. The merge and the edits share one undo run |
| `PATCH`, `DELETE /tags/{id}`, `POST /tags/change`, `POST /tags/merge`, `POST /tags/merge-many` | Change a tag (name, other names, category, place in the tree; nothing may end up above itself), many at once, merge tags into one, many groups at once, or delete one. Each is a run that can be undone: a merged or deleted tag is kept whole in the run, and comes back as it was |
| `GET /tags/{id}/examples`, `POST`, `PUT`; `PATCH /tag-examples/{id}`, `DELETE` | Pictures that show what a tag means, and ones that only look like it. `POST` takes one from a time in a scene, `PUT` a picture of your own. One that was taken away can be put back for 30 days with `{"gone": false}` |
| `GET /tags/tidy`, `POST /tags/link` | What may need tidying, compared also with the whole list of tags of each service with a key, read once a week or with `POST /tags/categories`; and linking tags to those tags, which gives them their category and, if asked, their name |
| `POST /moments/query`, `POST /moments/facets` | Moments, filtered like scenes: `tags` means the moment's own, everything else the scene it is in. Sorted newest first, by the scene's date or title, by name or shuffled |
| `GET /moments/{id}/picture`, `GET /moments/{id}/clip` | A moment's picture and a few silent seconds: Alcova's own, or for whole seconds Stash's in `generated/markers`. The missing ones are made with the scene's pictures, clips only when previews are made |
| `GET`, `POST /moments/clips/remake` | Clips Alcova made with another length than `moment_seconds`, `whole_moments` and the moment's end ask for now, for administrators. `GET` says how many, from which length to which, what they take now and about after, and lists the scenes with each clip. `POST` makes them again in the background; the old one is served until then. Clips in Stash's folder aren't among them |
| `GET /moments/{id}`, `POST /moments`, `PUT /moments/{id}`, `DELETE /moments/{id}` | One moment, as shown and as saved. Adding and changing send it whole: start, optional end, title, tags with the main one first. Its picture and clip are made again where it now is. Removing answers with what it was, which `POST /moments` puts back |
| `POST /moments/found/tags` | Gives words of the plugin that have no tag one, or makes it. For those who may edit |
| `GET /moments/found` | The scenes where moments or tags a plugin found wait for an answer, with how many, and with `ids` all of them in order. For those who may edit |
| `GET /scenes/{id}/found`, `POST /scenes/{id}/found/look`, `POST /scenes/{id}/found` | Moments a plugin found in a scene, for those who may edit: whether it is looking and how far it is, and what waits for an answer. `look` asks it to look, and `DELETE /scenes/{id}/found/look` stops that. While it waits, `held`, `paused` and `ahead` say why. `changed` is whether the plugin has another version or other settings since it last looked. Answers are lists of numbers: `add`, `refuse`, and `reopen` to take a no back. What is added is a run, so it can be undone |
| `GET /plugin-sources`, `POST /plugin-sources/look` | Where plugins come from and what is there, as read last; and reading it again ([sources](plugin-sources.md)) |
| `POST /plugins/{id}/install`, `POST /plugins/{id}/back` | Install or update a plugin from a source, with a yes to what it newly asks for; and go back to the version before |
| `GET`, `POST`, `DELETE /plugins/{id}/trial` | Try how fast a plugin is with each choice of its settings, where it runs; read the times and its suggestion; or stop the try. Changes no setting |
| `GET /plugins/{id}/labels`, `PUT /plugins/{id}/labels` | The words a plugin has used for what it found, and the tag each one adds. The administrator changes them: `{"jump": 12, "run": null}` |
| `PUT /scenes/{id}/intro` | Says where the intro ends in a scene, `0` for none, `null` for what the plugin says. For those who may edit |
| `GET /moments/results` | Every scene the plugin that finds moments went through, those it looked at last first: its line of what is on when, what was added, refused or waits, and why it failed if it did. `show` is `all`, `waiting`, `added`, `nothing` or `failed`, `label` keeps those with one of its words. For those who may edit |
| `GET /moments/words` | The words the plugin that finds moments has used so far |
| `GET /scenes/{id}/tracks` | What a plugin saw over the whole video, for everyone who sees the scene: rows with stretches, a score for every few seconds and where each first starts. `skip` is where the intro ends: the first of the labels in your own setting `skip_to`, or of those the plugin suggests |
| Moment filters | `moment.seconds` (start in seconds), `moment.length` (end minus start in seconds, absent without an end) and `moment.created_at` (Unix seconds) take numeric comparisons or `is_null`. `moment.title` takes `contains` or `is_null`. |
| `POST /performers/{id}/look-up` | Asks each database with a key about a performer: by the entry they are linked to, by their name, or by other words or a link to their page. Each answer is a match, whose photo `/matches/{id}/picture` loads; saving with `match` ties them to it and can take its photo (`photo_from_match`) |
| `PATCH /performers/{id}`, `PUT /performers/{id}/picture` | Change a performer by hand (only what is sent), or give them a new photo sent as the picture itself. Each is a run that `/runs/{id}/undo` puts back |
| `GET /runs`, `GET /runs/{id}` | Recent runs, and what one did scene by scene: changed (each field before and after, and where it came from), suggestions, nothing found, undone. Undo one scene with `/runs/{id}/undo` |
| `GET /log` | The server's last 5,000 lines since it started (administrators): `after`, `level`, `q`, `limit` |
| `POST /scenes/find-details` | Find details for many scenes in the background: `scenes`, or a `filter` and `q` as for `/scenes/query`. `want` chooses the fields and what happens to new performers. Only certain matches fill in, only what is empty; one run |
| `GET`, `DELETE /scenes/find-details` | How it goes, and the last run that can be undone; stop it |
| `PATCH /scenes/{id}` | Change a scene: only what is sent. Studios, performers and tags are an id, `{"name"}` for a new one, or `{"found"}` for one from the `match` being used. One run, undone with `/runs/{id}/undo` |
| `POST /scenes/{id}/use` | Fill in a scene from a match its look-up found |
| `GET /tags/categories`, `POST` | How many tags have a category such as "Hair color", and asking the services for them in the background |
| `GET /link-icon?host=` | The icon of a site a scene links to, unless the setting `link_icons` is off. The server asks each site once and keeps it; the browser never goes there |
| `POST /new-scenes/add` | Fill in a match: the certain one, a chosen one, or the first. `people` says who the unclear ones are |
| `POST /new-scenes/leave` | Takes them off the list |
| `POST /runs/{id}/undo` | Put back what a run changed, or only some scenes of it, except where someone has changed it since |
| `GET /matches/{id}/picture` | The picture of a match or someone in it, loaded by the server, so the service never sees who looks. A match lists all it has in `pictures`, with the size of each original; `image` asks for one of them. Saving takes the best one, or the one in `match_picture` |
| `GET`, `PUT`, `DELETE /services` | Which services have a key. The key is tried first, and never told |
| `POST /services/link` | Asks a service about every scene it doesn't know yet, by fingerprints only, in the background. `GET /services` tells how far it is, and the run to undo |
| `PUT /services/order` | The order they are asked in. The first that is certain fills in, the others what it leaves empty |

## Metadata
| | |
|---|---|
| `POST /{items}/{id}/lookup` | Ask services and scrapers. Answers candidates, changes nothing |
| `POST /{items}/lookup` | The same for someone or something not in the library yet, by name or link |
| `POST /{items}/{id}/apply` | Take chosen fields from a candidate |
| `POST /{items}/lookup-many` | The same for a list or a query, in the background: which fields, replace or not, what to do with new performers |
| `GET /matches`, `POST /matches/{id}` | Uncertain ones waiting for a person: apply or refuse |
| `POST /extension/page` | What the browser extension read, with the link; answers likely scenes |
| `/recipes` | Scrapers made by clicking: plain data, with a sample and what it should give |

## Libraries, scans and work
Built. Administrators only, except asking for a scan (a key that may edit is enough, for download tools) and events.

| | |
|---|---|
| `/libraries`, `/libraries/{id}/folders`, `/folders/{id}` | Libraries and their folders. Removing a folder removes its scenes, never its files |
| `GET /server/folders?path=` | Look around on the server's computer, to choose a folder |
| `POST /scans` | Look for new files: everywhere, or at one `path`. `force` accepts that many files are gone |
| `GET /scans` | What the last ones found |
| `GET /jobs`, `POST /jobs/retry`, `DELETE /jobs/failed` | What is being done, what waits, what failed and why, and how long the last 50 took (`recent`) |
| `POST /scenes/make-pictures` | Covers, previews and timeline pictures that are missing |
| `POST /scenes/forget-missing` | Removes scenes whose files are gone |
| `GET`, `PATCH /settings` | How often to look, what to skip, what to make, and how hard to work |
| `GET /events` | A stream: `{"library": n}` when there is something new to show, `{"work": true}` for whoever may edit |

## Plugins, workers, backups
| | |
|---|---|
| `/jobs/claim` | For workers on other computers |
| `/plugins`, `/slots/{name}`, `/badges` | As in the prototype, plus what a plugin asks to be allowed |
| `/backups` | Planned. See [stopped-server backup and restore](../backup-restore.md) for the current procedure. |

## What a plugin's key allows
`library:read`, `library:edit`, `personal:read`, `media:read`, `jobs`, and `network` with named hosts. The
administrator sees the list in plain words when turning it on. A change in what it asks for needs a new yes.
Its answers to one person only contain what that person may see.

## Tests that guard this
- Two people and a private library: walk **every** endpoint as the other person and look for anything from it,
  including counts, suggestions, events, pictures and errors. New endpoints fail the test until they're in it.
- The same walk as someone who may see every library but is limited to some scenes, which is how a mood leaves things out.
- The in-memory index against SQLite with random filters, as now, for two people with different access.
- The generated description compared with the last release, so nothing disappears by accident.
