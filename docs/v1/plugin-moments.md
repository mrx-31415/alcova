# Moments found by plugins

A plugin can look through a scene's video and say where something happens. Alcova keeps what it says apart from your own
moments: it waits below the scene until someone who may edit adds it or says no.

## The manifest and the job

```toml
adds = ["moments"]
reads = ["scene.video"]
```

It gets a job only when someone scans a scene in its tab, over the [worker protocol](plugin-media.md):

```json
{"type":"start","job":"job-7","input":{"kind":"moments","video":"/abs/scene.mp4","length":1830.5,"store":null,"out":"/abs/out/job-7/"},"settings":{}}
{"type":"progress","job":"job-7","done":0.4,"note":"Looking"}
{"type":"result","job":"job-7","moments":[{"label":"jump","start":312.5,"end":340,"sure":0.93}]}
```

The input holds nothing else about the scene: no title, tags, people or path of the library besides the file itself. On a
[worker machine](workers.md) the video is fetched for the job and deleted when it ends.

## What Alcova checks

| Part | Rule |
|---|---|
| `label` | The plugin's own word, 1–60 characters on one line |
| `start`, `end` | Seconds, within the video. `end` is optional and after `start` |
| `sure` | Optional, 0–1. Below 0.5 it is shown but not chosen |
| How many | At most 1,000 for a video |

One wrong moment fails the whole answer, and what was found before stays. An answer about a file that was replaced
meanwhile is dropped.

## Tracks

With its moments, a plugin may say what it saw over the whole video:

```json
{"type":"result","job":"job-7","moments":[],"tracks":{"spacing":10,"rows":[{"label":"run","blocks":[[30,60]],"scores":[0,5,20,95,97,90,-1],"first":27.5,"start":true}]}}
```

| Part | Rule |
|---|---|
| `spacing` | Seconds between two scores, 1–600 |
| `rows` | At most 60, each with a label of its own |
| `blocks` | Start and end of each stretch, in order and apart, at most 500 |
| `scores` | 0–100 from the start of the video on, −1 where it couldn't tell. At most 108,000 in all rows |
| `first` | Optional: when it is first clearly seen. Otherwise the first block counts |
| `start` | Whether the plugin would call this the start of the video |
| `color` | Optional, such as `"#ff8800"`. Its stretches, its found moments and the player's own line are drawn in it |

**Showing what it has so far.** A progress line may carry `tracks` as well, with `upto`: how far into the video, in
seconds, they go. The scene's page shows them fill in while the plugin looks. About once a second is enough. They are kept
in memory only, and ones that break the rules are left out while the job goes on. The result has no `upto`.

```json
{"type":"progress","job":"job-7","done":0.4,"tracks":{"spacing":10,"upto":240,"rows":[{"label":"run","color":"#ff8800","blocks":[[30,60]],"scores":[0,5,20,95,97,90,-1]}]}}
```

They show in a tab of their own below the player to everyone who sees the scene, and need no review: they change nothing in the library. Each
look replaces them.

**Skip intro** is a button in the player, and the key *s*, until the first of the rows that count as the start. Each
person can choose their own rows, for every scene at once, and no video is looked at again for it. An intro shorter than
five seconds has no button.

## Words and tags

A word becomes the tag with that name, or the only tag with that other name. An administrator can choose another tag, or
none, under Settings, Plugins. Without a tag the word becomes the moment's title.

## What waits

The Moments page starts with the scenes where found moments wait for an answer, and each opens at that part of its page.

## Answers stay

Looking again replaces only what is still waiting. It doesn't propose again what was added or refused, nor what you marked
yourself: the same word, or its tag, within 15 seconds counts as the same. Adding is a run under Settings, so it can be
undone: the moments go and wait again, except those changed since.

## Speed

The scene page asks for tracks and found moments after it is shown, only while such a plugin is on, and for found
moments only when you may edit. It reads by index
and never waits for the plugin. The page asks again about once a second, only while the plugin looks through that scene.
