# Version 1: the API

Everything the web app does goes through `/api/v1`, so phones, TVs, scripts and plugins can do the same.
The server is the only place with rules. The description (OpenAPI) is generated from the code, and the web
app's types are generated from that.

**Built so far:** [openapi.json](openapi.json), which a test keeps equal to the server. Each server shows it at `/api`, where every
request can be tried on your own library. What is below and not in there is still to come.

## Rules for every request
- **Who:** a session cookie, or `Authorization: Bearer` with an API key or a plugin's key. When sign-in is
  off, a request without either is the one person there is. Keys are never accepted in an address.
- **Other websites are refused:** a change needs a matching `Origin`, or none together with a key, and the
  `Host` must be one the server knows.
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
| `POST /pairings`, `POST /pairings/{code}/confirm` | A TV asks for a code, a phone confirms it |
| `/me/keys` | My API keys. The key itself is in the answer once |
| `/people`, `/libraries` | Administrators only: people, folders, and who sees what |

## The library
`{items}` is `scenes`, `performers`, `studios`, `tags` or `markers`.

| | |
|---|---|
| `POST /{items}/query` | Filter, search, sort, page. Changes nothing |
| `POST /{items}/facets` | Counts for tags, performers and studios within a query |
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
- Several values mean any of them. "All of these" is one condition per value, and leaving something out is `not`.
  Counts for a list where any is enough leave out what is already chosen in that list.
- **One performer who fits everything** is one condition: `{"performer": {"age": ["", 29], "cm": [176, ""],
  "cup": [4, ""], "hips": [38, ""], "in": {"type": ["Natural"]}, "out": {}}}`. Age means the age in that scene, cup is
  a step (AA is 0, D is 4) and hips are in inches. Two separate conditions could be met by two people.
- The interface makes sets joined by "or", each with everything in it required: `{"any": [{"all": […]}, {"all": […]}]}`.
  Any other tree is allowed here, also ones the interface can't show.
- On performers: `age`, `height`, `breasts`, `butt`, `shape` (worked out), `height_cm`, `bust`, `cup`, `waist`, `hips`, `country`, `scenes` and more.
- `GET /fields` lists every field with its kind, its operations and a label, so a client can build its filter
  screen from it. Fields that plugins add will appear there too.
- A page says `total` and the library's `revision`. If that changes while scrolling, reload what is visible.

## Personal
| | |
|---|---|
| `PUT /me/ratings/{kind}/{id}`, `PUT /me/favorites/{kind}/{id}` | `DELETE` takes it away |
| `POST /me/plays` | Started, position every 10 seconds, ended. A play counts after a minute or 10% of the video |
| `GET /me/history`, `GET /me/continue` | What I watched, and what I can resume |
| `/me/filters` | Saved filters |

## Playing
| | |
|---|---|
| `POST /scenes/{id}/playback` | The client says what it can play; the answer is the address to use |
| `GET /media/{ticket}` | The video. A ticket is for one file and one session, and ends after a day |
| `GET /pictures/{hash}?w=` | Covers and photos; never change, so they may be kept forever |
| `GET /scenes/{id}/preview`, `/sprites` | Hover preview and timeline pictures |

Tickets let players outside the browser work without giving them a key. Pictures also need a session, and
the server checks that the person can see something that uses them.

## Metadata
| | |
|---|---|
| `POST /{items}/{id}/lookup` | Ask services and scrapers. Answers candidates, changes nothing |
| `POST /{items}/lookup` | The same for someone or something not in the library yet, by name or link |
| `POST /{items}/{id}/apply` | Take chosen fields from a candidate |
| `POST /{items}/lookup-many` | The same for a list or a query, in the background: which fields, replace or not, what to do with new performers |
| `POST /runs/{id}/undo` | Put back what a run changed, except where someone has changed it since |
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
| `GET /jobs`, `POST /jobs/retry`, `DELETE /jobs/failed` | What is being done, what waits, what failed and why |
| `POST /scenes/make-pictures` | Covers, previews and timeline pictures that are missing |
| `POST /scenes/forget-missing` | Removes scenes whose files are gone |
| `GET`, `PATCH /settings` | How often to look, what to skip, what to make, and how hard to work |
| `GET /events` | A stream: `{"library": n}` when there is something new to show, `{"work": true}` for administrators |

## Plugins, workers, backups
| | |
|---|---|
| `/jobs/claim` | For workers on other computers |
| `/plugins`, `/slots/{name}`, `/badges` | As in the prototype, plus what a plugin asks to be allowed |
| `/backups` | Make, list, download |

## What a plugin's key allows
`library:read`, `library:edit`, `personal:read`, `media:read`, `jobs`, and `network` with named hosts. The
administrator sees the list in plain words when turning it on. A change in what it asks for needs a new yes.
Its answers to one person only contain what that person may see.

## Tests that guard this
- Two people and a private library: walk **every** endpoint as the other person and look for anything from it,
  including counts, suggestions, events, pictures and errors. New endpoints fail the test until they're in it.
- The in-memory index against SQLite with random filters, as now, for two people with different access.
- The generated description compared with the last release, so nothing disappears by accident.
