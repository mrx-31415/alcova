# Moments found by plugins

A plugin can look through a scene's video and say where something happens. Alcova keeps what it says apart from your own
moments: it waits below the scene until someone who may edit adds it or says no.

## The manifest and the job

```toml
adds = ["moments"]
reads = ["scene.video"]
```

It gets a job when someone runs it on a scene in its tab or on many at once, and for new scenes if an administrator chose that, over the [worker protocol](plugin-media.md):

```json
{"type":"start","job":"job-7","input":{"kind":"moments","video":"/abs/scene.mp4","length":1830.5,"understands":["more","detail"],"store":null,"out":"/abs/out/job-7/"},"settings":{}}
{"type":"progress","job":"job-7","done":0.4,"note":"Looking"}
{"type":"result","job":"job-7","moments":[{"label":"jump","start":312.5,"end":340,"sure":0.93}],"tags":[{"label":"Beach","sure":0.8}]}
```

The input holds nothing else about the scene: no title, tags, people or path of the library besides the file itself. On a
[worker machine](workers.md) the video is fetched for the job and deleted when it ends.

## What Alcova checks

| Part | Rule |
|---|---|
| `label` | The plugin's own word, 1–60 characters on one line |
| `start`, `end` | Seconds, within the video. `end` is optional and after `start` |
| `sure` | Optional, 0–1. Below 0.5 it is shown but not chosen |
| `more` | Optional: up to 5 further words for the moment, such as which kind it is |
| `tags` | Optional: up to 100 words that fit the whole scene, each once, with an optional `sure` |
| How many | At most 1,000 for a video |

A part Alcova doesn't know is refused. `understands` names what was added after the first version, so a plugin leaves out
what isn't in there and works with older ones as well.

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
| `detail` | Optional: this is seen beside what happens, such as clothes |
| `color` | Optional, such as `"#ff8800"`. Its stretches, its found moments and the player's own line are drawn in it |

**Showing what it has so far.** A progress line may carry `tracks` as well, with `upto`: how far into the video, in
seconds, they go. The scene's page shows them fill in while the plugin looks. About once a second is enough. They are kept
in memory only, and ones that break the rules are left out while the job goes on. The result has no `upto`.

```json
{"type":"progress","job":"job-7","done":0.4,"tracks":{"spacing":10,"upto":240,"rows":[{"label":"run","color":"#ff8800","blocks":[[30,60]],"scores":[0,5,20,95,97,90,-1]}]}}
```

Rows with `detail` aren't in the one line. They are listed as *Also seen*, with lanes of their own. Between their blocks it
may be there as well, and the page says so.

They show as one line under the video, whichever part of the page is open, with the rest in a tab of the plugin's own. Everyone who sees the scene sees them, and they need no review: they change nothing in the library. Each
look replaces them.

Going over the line or the lanes with a finger shows the frame in the player, and the video goes there when one lets go.
On a TV the arrow keys lead from the player down to the line: left and right move along it, and the middle button plays.

**Skip intro** is a button in the player, and the key *s*, until three seconds before the first of the rows that count as
the start. Under *Intro…* each person can choose their own rows, from all the words the plugin has used, for every scene at
once, and no video is looked at again for it. An intro shorter than five seconds has no button.

Someone who may edit can say where it ends in one scene, or that it has none (`PUT /scenes/{id}/intro`). That is for
everyone, and stays when the plugin looks again. A person can also have it skipped by itself when a video plays from its
start. Going on from where one stopped before goes first, and *Play the intro* goes back.

## Words and tags

A word becomes the tag with that name, or the only tag with that other name. An administrator can choose another tag, or
none, under Settings, Plugins. Without a tag the word becomes the moment's title.

A moment's further words (`more`) become more tags of it. One that is no tag is shown but left out when the moment is added.

Who goes through what was found can give a word without a tag one of the tags there are, or a new one with its name. That
holds from then on, and also for the moments added before with only the word as their title, if wanted
(`POST /moments/found/tags`). Words that have a tag are left to an administrator.

**Corrections.** Before it is added, a found moment's start, end, title and tags can be corrected, in the editor of any other
moment. They are sent with the answer as `change`. What the plugin said is kept, so looking again still knows it, and undoing
proposes it as it was found.

## Tags for the whole scene

What a plugin says in `tags` waits beside the moments, without those the scene has already. Adding one whose word is no
tag yet makes that tag, and undoing takes it away again.

## Under Background work

It says which plugin goes through which scene, what the plugin says it is doing, how far it is and about how long that still
takes, and on which machine. What is done says what was found and how long each step took: each different `note` is a
step, and one that only counts on, such as *Frame 2 of 90*, stays the same step. The log has a line when a plugin's job
starts and one when it ends. Whom recommendations are made for is in neither.
Copying a video to a worker machine is a step of its own. While it goes through one video, the next is copied already, and then says that it waits for the one before it. Work that can't go on says why: the plugin is off, no machine
is chosen for it, or that machine is asleep.

## Many scenes

*Run*, with the plugin's name, is among what can be done with selected scenes, all that a filter finds, a studio and a collection. It first says
how many scenes there are to go through. Those the plugin did before with the same version and settings are left out unless
chosen. They wait behind everything else there is to do, a scene someone opens and runs it on goes first, and those still
waiting can be stopped. The scene's own page says what it waits for, and has a *Stop*. One that is running is told to `cancel` at its
next `progress`, and what it found before stays.

`POST /moments/scan` takes `scenes`, a `query` or a `collection`, and with `count` only counts. With `limit` it takes only the first so many that it hasn't gone through and that aren't waiting.

## New scenes, and adding without asking

Both are off until an administrator turns them on for the plugin under Settings, Plugins. *Run on new scenes by itself*
is for scenes that are added from then on. What it finds then waits, or what it is sure of is added (0.5 or more, or
nothing said), or everything. Tags that aren't there yet always wait. What is added by itself within twelve hours is one
entry under Changes, which can be undone for all of it or for one scene.

## What waits

When a plugin is through with what it was asked to do, the list of scenes says what it found. The Moments page starts with
the scenes where moments or tags wait for an answer.

From both one goes through them, scene after scene: what has a tick is added, the rest isn't proposed again, and the next
scene opens. A scene can be left for later. *Undo* goes back to the scene before, and all that was added on the way is one
entry under Changes.

`GET /moments/found` lists them, with the ids of all in order when asked for `ids`. An answer may name the `run` of the one
before it, to stay in the same entry.

## Results

`GET /moments/results` lists every scene the plugin went through, also those where it found nothing or didn't work, with
how many there are of each. For each scene there is a single line of what there is most of at each time, worked out by
the server the same way as the scene's page does it, so that the scores of every scene don't have to be sent. The page is
under More, and the message after a run and the top of Moments lead to it. What the plugin is sure of can be added there,
or all of it refused, and both can be taken back. What it isn't sure of waits until someone has looked.

## Answers stay

Looking again replaces only what is still waiting. It doesn't propose again what was added or refused, nor what you marked
yourself: the same word, or its tag, within 15 seconds counts as the same. Adding is a run under Settings, so it can be
undone: the moments go and wait again, except those changed since.

## Speed

The scene page asks for tracks and found moments after it is shown, only while such a plugin is on, and for found
moments only when you may edit. It reads by index
and never waits for the plugin. The page asks again about once a second, only while the plugin looks through that scene.

## Trying what suits the hardware

A plugin that is much faster on one computer than on another can measure that, so nobody has to guess its settings:

```toml
trial = true
[settings]
model = "Fast"
[choices]
model = ["Fast", "Accurate", "Large"]
```

An administrator starts a try in the plugin's settings. It runs where the plugin's jobs run, on this server or a worker
machine, with the settings as they are:

```json
{"type":"start","job":"job-8","input":{"kind":"trial","video":"/abs/scene.mp4","length":612.0,"store":"/abs/store","out":"/abs/out/job-8/"},"settings":{"model":"Fast"}}
{"type":"progress","job":"job-8","done":0.3,"note":"Trying the accurate model"}
{"type":"result","job":"job-8","with":"the graphics card","options":[{"settings":{"model":"Fast"},"seconds":32.5},{"settings":{"model":"Large"},"seconds":71}],"suggested":1}
```

| Part | Rule |
|---|---|
| `with` | What it ran on, 1–60 characters on one line |
| `options` | 1–60 choices. `settings` holds only settings that have `[choices]`, each with one of them |
| `seconds` | How long an hour of video takes with it |
| `suggested` | Which of the options it would take, counted from 0 |

The video is one of the library, of the most common kind and about fifteen minutes long if there is one. The plugin says nothing
about the video, and Alcova doesn't say which it was. Alcova keeps the last try of each computer and changes no setting
until someone presses the button.
