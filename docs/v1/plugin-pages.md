# Pages made by plugins

A plugin can make pages of its own, such as Curator's *Insights*. It hands over **blocks of data**, never code. Alcova
checks them, keeps them and draws them. So a page follows the theme, SFW mode and the screen it is on, opens without
waiting for the plugin, and a phone or TV app can draw it too. A plugin can also
answer [requests of its own](plugin-api.md).

These pages only show things. For pages that react to what someone chooses there are [interactive pages](plugin-screens.md).

## How a page comes in

Pages are made together with a person's [lists](plugin-recommendations.md), from the same copy of what that person sees
and did, and after the same yes. The manifest asks for both:

```toml
adds = ["recommendations", "pages"]
reads = ["person.library"]
```

The file the result names has `pages` beside `lanes`:

```json
{"lanes": [], "pages": [{"id": "insights", "name": "Insights", "about": "From 120 scenes you watched", "sections": [
  {"title": "What sets you apart", "about": "Its share of what you watch, and of your library", "blocks": [
    {"block": "bars", "unit": "share", "series": ["What you watch", "Your library"], "rows": [
      {"thing": {"kind": "tag", "id": 12}, "values": [0.31, 0.06], "note": "5.2×"}]}]}]}]}
```

## Blocks

| Block | Has | Drawn as |
|---|---|---|
| `text` | `text`, at most 600 characters. Line breaks stay, nothing else is formatted | A paragraph |
| `numbers` | `numbers`: `label`, `value`, `unit`. At most 12 | Large numbers beside each other |
| `bars` | `unit`, `series` (1–2 names), `rows` with a value for each series | One or two bars per row, on one scale |
| `lines` | `unit`, `points` (at most 60 names), `rows` with a value or null for each point, and `value` | A small line per row, on one scale. Going over one shows that point in all |
| `changes` | `unit`, `rows` with `from` and `to` | An arrow and both numbers |
| `things` | `title`, `tone` (`good` or `bad`), `things` | Names beside each other, each a link |
| `scenes` | `scenes`: `id`, `note` | The usual cards |

- `unit` is `count`, `share` (0–1, shown as a percentage) or, for `numbers` only, `date` (seconds since 1970).
- A row is about a `thing` (`kind`: `performer`, `studio` or `tag`, and `id`) or has a `label`, never both. Where it fits, it
  has a `note` of at most 80 characters.
- There is no block for HTML, scripts, pictures or addresses.

| Limit | |
|---|---|
| Pages | 8, each at most 256 KB, with an `id` of lowercase letters, digits and dashes |
| Sections in a page, blocks in a section | 20, 10 |
| Rows in a block | 60 |

One mistake fails the whole answer, lists included, and what was there before stays.

## Who sees what

- Only the person a page is made for gets it. Their no deletes it.
- **Names are Alcova's.** A plugin gives IDs, and Alcova puts the name in when the page is opened. A row about something
  the person can't see, or that is gone, is left out. A plugin that sends a name of its own is refused.
- Numbers can't be taken apart that way. When a person sees other libraries than when the page was made, it doesn't show until
  a new one is there.
- `label`, `note` and `text` are the plugin's own words. They must not name anything in the library.

`GET /me` lists a person's pages and `GET /me/pages/{plugin}/{page}` has one, with the cards of its scenes. The menu links to
each page, and so does the page with the plugin's lists.

## What comes next

Blocks are added when a plugin needs one that others could use too. Planned, in this order:

1. **Choose:** two things to pick from, for matchups. Alcova keeps the answer and gives it to the plugin with its next
   job, so a pick never waits. [Picks](plugin-picks.md) has the design.
2. **Things that aren't in the library,** as cards, for finding new scenes.
3. **Other places:** a block on the page of a scene, performer, studio or tag.
4. [Tracks and found moments](plugin-moments.md) as blocks of the same family.
