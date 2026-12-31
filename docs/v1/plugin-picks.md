# Picks: which of two do you prefer

**Design. The first step is built:** Alcova keeps picks. Pairs, the page and the plugins come after, see [Steps](#steps). How someone can choose between two performers, studios or tags, where the choice is kept, and how a
plugin learns from it. It is made for two plugins: *Matchups*, which asks, and *Curator*, which makes [lists](plugin-recommendations.md)
and learns.

## The idea

**The pick is the person's, as a rating is. Alcova keeps it. Plugins say what to ask, and may learn from the answers.**

So asking and learning can be two plugins that don't know each other. Either can be replaced or removed, and no pick is lost.
Plugins still can't read each other's data: picks are Alcova's, and each plugin asks for them by itself.

| | Does |
|---|---|
| **Alcova** | Shows two things side by side, keeps the picks, hands them to plugins that may have them |
| **Matchups** | Says which pairs are worth asking, and shows where everyone stands |
| **Curator** | Uses picks for its lists. Can also say which pairs would help it most |

## A pick

| Part | Is |
|---|---|
| `kind` | `performer`, `studio` or `tag`. Both sides are of the same kind |
| `left`, `right` | Their ids, as they were shown |
| `says` | `left`, `right`, or `tie`: both the same |
| `scene` | The scene both were shown from, or none. See [below](#two-from-one-scene) |
| `at` | When |

- **Every pick means the same:** *which would you rather see more of?* A client may word it otherwise, a plugin may not. Picks from
  different questions couldn't be counted together.
- **Leaving a pair out is not a pick.** It only means not now: the pair isn't asked again for 30 days, and no plugin gets to know.
- The same pair can be picked again later. All picks stay, with their time, and a plugin decides what an old one is worth.
- A pick doesn't change a rating or a favourite, and isn't sent to Stash.

### Two from one scene

Someone who liked a scene with two performers didn't say because of whom. Asking exactly that teaches the most, so a pair can name the
scene both are in, and the pick keeps it. Without this a plugin could only guess from the pick which scenes it was about.

### When things change

| | Then |
|---|---|
| Two things are merged | Picks about the one that goes are about the one that stays. A pick between those two goes |
| A thing is deleted | Its picks go |
| The scene of a pick is merged or deleted | The pick is about the scene that stays, or keeps no scene |
| Either is undone | The picks are as they were. One that was taken back meanwhile stays so, and one made since stays where it is |
| Someone can't see a thing any more | Its picks stay, but show nowhere and go to no plugin, until they can see it again |
| A person is removed | Their picks go |
| A plugin is removed or turned off | Picks stay |

## Pairs, made ahead

A plugin hands over pairs with its result, and Alcova keeps them until its next. **No page waits for a plugin**: a pair is there at once, also
on a TV, and also while the plugin's program doesn't run.

```toml
adds = ["pairs", "pages"]
reads = ["person.library", "person.picks"]
```

```json
{"pairs": [
  {"kind": "performer", "left": 12, "right": 40, "scene": 812, "worth": 0.9},
  {"kind": "studio", "left": 3, "right": 8, "worth": 0.4}]}
```

- At most 500 pairs of each kind. `worth` is from 0 to 1.
- Alcova leaves out pairs with something the person can't see, that were put off, or that were picked since they were made. The two
  sides can swap places, so that the left one isn't always the likelier.
- **Several plugins can hand over pairs.** They take turns, each with its best first, as the `worth` of one says nothing about that of
  another. So Matchups works alone, and gets better questions when Curator is there too.
- After picking for a while the pairs left are less good than they could be. New ones are made by the rules for
  [lists](plugin-recommendations.md#when): after three quiet minutes, at most every half hour. If that turns out too slow, a plugin's
  program could be [asked](plugin-api.md) for a next pair, with these as what shows until it answers.

## The page

It is the shape `compare` of [interactive pages](plugin-screens.md#shapes). The plugin says which kind, Alcova does the rest:

```json
{"id": "performers", "name": "Performers", "shape": "compare", "main": [{"block": "compare", "kind": "performer"}]}
```

| | Computer | Phone | TV |
|---|---|---|---|
| Pick | Click, or left and right arrow | Tap | Left and right, then OK |
| The same | Button, or down arrow | Button | Button below |
| Not now | Button, or S | Button | Button below |
| Take back the last one | Button, or Z | Button | Button below |

- Each side has the name, the picture and up to four scenes. Performers and studios show scenes of their own, and a tag shows scenes that
  have it and not the other. For two from one scene, that scene shows first.
- The next pair is loaded before it is needed. A pick is sent behind it, with a `request` of the client's, so that sending it again after
  a lost connection doesn't count twice.
- SFW mode covers the pictures as anywhere else.
- **Where everyone stands** is a page the plugin makes from [blocks](plugin-pages.md) that are there.

## Requests

Those with `pairs` aren't there yet.

| Request | Does |
|---|---|
| `GET /me/pairs?kind=performer` | The next pairs, with what is needed to show them |
| `POST /me/picks` | Keeps one: `request`, `kind`, `left`, `right`, `says`, `scene` |
| `POST /me/pairs/skip` | Not now |
| `GET /me/picks` | One's own picks, newest first. `kind`, `offset` and `limit` |
| `DELETE /me/picks/{id}` | Takes one back |
| `DELETE /me/picks?kind=performer` | Takes all of a kind back. The client asks first |

They are the person's own: nobody else gets them, an administrator neither. A key that only reads can't pick.

## Who gets picks

A plugin with `reads = ["person.picks"]` gets a table `picks` in the copy it already gets, with the columns
`kind, left_id, right_id, says, scene_id, at`. It isn't told whose pair it was.

- Each person says yes for themselves, as for [lists](plugin-recommendations.md#two-times-yes). A plugin that got a yes before it read
  picks has to ask again, and works on without picks until then.
- A new pick counts as a change, so lists are made again by the same rules as after a rating.

## Picks from elsewhere

Someone who comes from Stash may have hundreds of picks in Curator, and shouldn't start again. The file with those answers goes to Curator,
which knows what its numbers mean. With `adds = ["picks"]` it hands them on, once:

```json
{"picks": [{"ref": "performer-118", "kind": "performer", "left": 12, "right": 40, "says": "left", "at": 1700000000}]}
```

- `ref` is the plugin's own name for it. The same `ref` again changes nothing, so the same file can be given twice.
- One that was taken back in Alcova stays taken back.
- Taking the file back takes these picks back too. The person sees how many that are first.
- From then on Curator counts only Alcova's picks. Otherwise each would count twice.

## What is lost

- **Good questions need Curator.** What it asks now is chosen by how much an answer would change its lists. Matchups alone knows only the
  library, history, ratings, favourites and earlier picks, so it asks about who is seen most and was compared least.
- **Two plugins to install** to pick and to have it count in lists. The page says so when no plugin that is on reads picks.
- **Tags change nothing at first.** Curator doesn't use picks between tags for its lists yet, also not in Stash.

## Instead

| | Why not |
|---|---|
| Matchups stays in Curator | It is a large part of Curator, and couldn't be used without it. Picks would go with Curator |
| The Matchups plugin keeps the picks | Then Curator would have to read another plugin's data, or do without |
| A plugin's program says what comes next, as in [`review`](plugin-screens.md#a-page-to-answer-on) | Each pair would wait for a program that has to know someone's whole library. There a picture belongs to the plugin's own training. Here an answer is about the person |
| A number instead of a pick | Ratings are there. Between two it is easier to say than how many stars |

## Steps

| | What | Done when |
|---|---|---|
| 1, built | Alcova keeps picks: requests, merging, deleting, undo, access | Tests cover each line of [When things change](#when-things-change) |
| 2 | Pairs from plugins, and the page `compare`, tried with a made-up plugin | It works with a mouse, a finger and arrow keys alone |
| 3 | Matchups with performers, then studios | It is useful without Curator |
| 4 | Curator reads picks, hands over pairs, and passes on those from Stash | The same picks give the same lists as when Curator kept them |
| 5 | Tags | Curator uses them for its lists |
