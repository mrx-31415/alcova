# Moments found by plugins

A plugin can look through a scene's video and say where something happens. Alcova keeps what it says apart from your own
moments: it waits below the scene until someone who may edit adds it or says no.

## The manifest and the job

```toml
adds = ["moments"]
reads = ["scene.video"]
```

It gets a job only when someone presses *Find moments* on a scene, over the [worker protocol](plugin-media.md):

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

The scene page asks one small question, only for those who may edit and only while such a plugin is on. It reads by index
and never waits for the plugin. The page asks again every 1.5 seconds only while the plugin looks through that scene.
