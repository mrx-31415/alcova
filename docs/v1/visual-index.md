# Frames of videos as vectors

A plugin can turn frames of a video into vectors: lists of numbers that are alike for pictures that are alike. Alcova keeps
them, so that search and other programs can use them while the computer that made them sleeps. It is one shared base for
whatever needs it, and knows nothing about what the vectors are used for.

**So far:** the plugin's side and the keeping. Nothing asks for vectors yet: requests to make, fetch and search them come next.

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

## A new version of a model

Vectors of two models can't be compared, not even of two versions of one. So a profile is exactly one model: its name, the
hash of its weights, how pictures are prepared, and the length of a vector. If any of them changes, it is a new profile
beside the old one, and the old one stays whole and usable until its plugin's vectors are deleted.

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
- At start-up, rows whose bytes aren't there are removed, and files nothing uses are deleted.
- Turning a plugin off keeps its vectors. Deleting what it made, or removing the plugin, deletes them.

Ten seconds and 1,024 numbers take about 0.4 MB for an hour of video.
