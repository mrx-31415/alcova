# Frames of videos as vectors

A plugin can turn frames of a video into vectors: lists of numbers that are alike for pictures that are alike. Alcova keeps
them, so that search and other programs can use them while the computer that made them sleeps. It is one shared base for
whatever needs it, and knows nothing about what the vectors are used for.

**So far** this is for programs: there are requests for all of it, and nothing in the app to start it or to search with.

## The manifest and the job

```toml
adds = ["frame-embeddings"]
reads = ["scene.video"]

[profile]
model = "example-b16"
weights = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"
preparation = "whole picture, 224, v1"
dims = 1024
```

```json
{"type":"start","job":"job-7","input":{"kind":"frame-embeddings","video":"/abs/scene.mp4","length":1830.5,"spacing":10,"profile":{"model":"example-b16","weights":"9f86…","preparation":"whole picture, 224, v1","dims":1024},"store":"/abs/store","out":"/abs/out/job-7"},"settings":{}}
{"type":"progress","job":"job-7","done":0.4,"note":"Looking"}
{"type":"result","job":"job-7","frames":{"file":"frames.bin","count":183,"sha256":"5b1c…","profile":{"model":"example-b16","weights":"9f86…","preparation":"whole picture, 224, v1","dims":1024},"stream":0,"time_base":[1,90000],"start_us":0,"missed":[{"from":90,"to":90,"why":"no picture"}]}}
```

The video is cut into windows of `spacing` seconds, the last one shorter. The plugin takes one frame from each, preferably
one that stands by itself (a keyframe), as that is quickest. Two frames can be almost two windows apart.

`file` holds `count` records in order, without anything between them. Numbers are little-endian:

| Bytes | What |
|---|---|
| 4 | The window, from 0, as an unsigned number |
| 8 | The time the decoder gave the frame (its PTS), as a signed number in steps of `time_base` |
| `dims` | The vector, a signed byte for each number. Scale each vector so that its largest number is 127 or −127 |

Only a vector's direction counts, so the scale isn't kept. `start_us` is when the file starts, in millionths of a
second. Never work out a time from the window: say what the decoder said.

## What Alcova checks

- The file's length and hash, and that it is at most 32 MB.
- Every window has one frame or is named in `missed`, with a reason of 1–60 characters. At least one has a frame.
- Frames are in order, and each time is within its window and the video.
- No vector is all zeros.
- The profile is the one of the job. The plugin says the one it *used*: a worker machine may still have the version before.
- The video is still the same file. Otherwise the result is dropped.

One mistake fails the whole result, and what was kept before stays.

## Exact moments

The index has a picture for every ten seconds or so. A plugin that knows the second something is at asks
[`visual.exact`](plugin-api.md) for the vector of exactly that picture. A plugin that makes vectors offers this with
`points = true` in its manifest, and then also gets jobs with another `kind`:

```json
{"kind": "points", "video": "/library/one.mp4", "length": 1831.4, "profile": {"model": "…"}, "store": "…", "out": "…",
 "times": [{"id": "7", "us": 453500000}]}
```

- `times` has up to 256 moments, in millionths of a second from the start of the video. The picture is the one Alcova shows there with
  `exact=true`: the first that begins at that time or after it. The one nearest in the index doesn't count.
- The result is `{"points": {"file": "points.bin", "sha256": "…", "profile": {…}, "count": 1, "items": […]}}`. `items` has one for each of `times`, in that
  order, with the same `id` and `us`. It has a `row` in the file, and `time_base`, `start_us` and `pts` as frames have, or an `error`.
- The file has only the vectors, one after another.

They are made with the same model, so they can be compared with the index. They go before the videos of a long run, count only
while the file is the same, and aren't found by a search.

## Making them for many scenes

Whoever can edit may start it, with a key that edits:

```json
{"plugin": "example-embeddings", "query": {"filter": {"field": "tags", "op": "any", "value": [12]}}, "limit": 500, "count": true}
```

`POST /visual/indexing` takes scenes, a question as for `/scenes/query`, or a collection. With `count` it only says how
many scenes it would be and about how much room their vectors take. `GET /visual/indexing` says how far it is, and
`DELETE /visual/indexing?plugin=…` takes back what still waits. Asking again passes over what is there, so that is also
how to go on.

- **It gives way.** Everything else goes first, and no new video is begun while someone plays one.
- **It tries again.** A video that didn't work is tried three times. After five failures in a row all of it waits for
  15 minutes, as a disk or a machine may be away. Asking for more goes on at once.
- **It leaves room.** It stops before less than 5 GB is free where Alcova keeps its data.
- **Videos aren't copied** to worker machines, unless the request says `copy`. A machine takes only videos it reads from
  [a folder of its own](workers.md). Those that no machine reads are made on the server if the plugin may run there, and
  are left out otherwise (`far`).

## Asking for them

Any program can, with a key that only reads (`Authorization: Bearer`, made under Me). It sees what its owner sees. For a
program that other people run, make a member of its own, who sees only the libraries it needs. The details are in the
[description](openapi.json).

| | |
|---|---|
| `GET /visual/profiles` | The models there are vectors of. Every other request needs the number of one |
| `GET /visual/scenes/{id}/frames?profile=1` | A scene's frames with their times, and which windows have none |
| `GET /visual/frames/{frame}/picture?size=review` | Exactly that frame as a JPEG, at most 480 (`preview`) or 1,280 (`review`) on its longest side |
| `POST /visual/vectors` | The vectors of up to 1,000 frames, as numbers or as bytes in base64 |
| `POST /visual/search` | The scenes with the frames most like another, or furthest in any direction |

```json
{"profile": 1, "queries": [{"name": "like this", "frame": "812-45"}], "filter": {"field": "tags", "op": "any", "value": [12]}, "exclude": [812], "limit": 24, "views": 3}
```
```json
{"compared": 340, "results": [{"name": "like this", "scenes": [{"scene": 77, "frames": [{"id": "1290-12", "seconds": 124.5, "score": 0.81}]}]}]}
```

- **Hidden scenes change nothing.** Only scenes you can see and that fit the conditions are compared.
- **Below 400,000 frames a search compares every one.** With more, short codes of all frames pick the 2,000 most promising
  scenes for each query (or 20 for each result, if that is more), and all frames of those are compared. The answer says
  which way it was (`exact`), and a request can ask for every frame with `"exact": true`.
- **A score** is how alike two pictures are to the model, from −1 to 1. It isn't how sure anything is.
- **A direction of your own** (`vector`) can be what a classifier learned. A constant it adds changes no order, so leave it out.
- **Keep the scene and the seconds** beside a frame's id if you want to remember it: an id ends when its video is
  replaced or looked at again.
- A picture is cut from the video when it is asked for. The last ones are kept in memory, up to 64 MB. If the video
  doesn't give that frame, the answer is `no_frame`, never another frame.

In Python, bytes become vectors with `np.frombuffer(base64.b64decode(v), np.int8).astype('f')`, then divide by the length.

## A new version of a model

Vectors of two models can't be compared, not even of two versions of one. So a profile is exactly one model: its name, the
hash of its weights, how pictures are prepared, and the length of a vector. If any of them changes, it is a new profile
beside the old one, and the old one stays whole and usable until it is deleted (`DELETE /visual/profiles/{id}`) or all its
plugin made is.

- **What can change a vector belongs in the profile, never in a setting.** Alcova doesn't make vectors again when a setting changes.
- A program that learned from vectors, such as a classifier, has to learn again for a new profile. What people said about
  a frame stays right if it is kept with the video and the time, not only with the frame's number.
- Several plugins that make vectors can be on, each with its own profile.

## How they are kept

SQLite has a row for each video and profile. The vectors are in files below `visual/` in the data folder, each made to stop
growing at about 64 MB. A video's vectors are added at the end and synced to disk, and count once their row is there. So
after a crash there may be unused bytes, and never half a video.

- Vectors count only while the file has the size and time it had. One that was replaced has none, at once.
- A set of frames has a number that is never used again, so an old reference never means another frame.
- When a file is full, older ones that are less than three quarters used are emptied into the new one and deleted.
- At start-up, rows whose bytes aren't there are removed, and files nothing uses are deleted.
- Turning a plugin off keeps its vectors. Deleting what it made, or removing the plugin, deletes them.

**Codes.** Beside each file that is full, `….codes` has one bit for each number of a vector, whether it is above the
average, and one number for how far off that is. They take an eighth of the room. The first search that needs them makes
them, which takes a few seconds for a large library. They can be deleted at any time.

Measured with 4.5 million frames of 24,000 scenes, real vectors repeated with noise to get that many, on a laptop processor
with 12 cores that did other work too: 0.16 s for a search, and 0.41 s when comparing every frame. With nothing in memory
0.5 s and 1.6 s. In 20 searches the best 24 scenes were the same each time, and of the best 100 at least 99.

Ten seconds and 1,024 numbers take about 0.4 MB for an hour of video.
