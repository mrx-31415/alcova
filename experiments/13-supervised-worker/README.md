# Plugin work in a process the server watches

Can heavy plugin work, such as AutoSeek finding events in videos, run as a separate program that Alcova starts,
watches and stops, without trusting anything it says? A trial for [X5](https://github.com/mrx-31415/alcova/issues/41),
with a fake detector instead of a model. Its own workspace: nothing here is built with Alcova.

| | |
|---|---|
| [`src/lib.rs`](src/lib.rs) | The supervisor: starts the worker, runs one job at a time, checks every line and every proposed time |
| [`src/bin/fake-detector.rs`](src/bin/fake-detector.rs) | A separate program that speaks the protocol and "finds" two events in any clip. A job's `mode` setting makes it misbehave |
| [`tests/worker.rs`](tests/worker.rs) | One test for each thing that can go wrong |
| [`src/bin/trial.rs`](src/bin/trial.rs) | What it costs: starting, a job, and handling each failure |

Needs `ffmpeg` and `ffprobe` on the path, for the made-up clip (ffmpeg's test pattern, 8 seconds).

```sh
cd experiments/13-supervised-worker
cargo test --release
cargo build --release && ./target/release/trial
```

Both fail with an error status when a check stops holding. Alcova's own checks never build this workspace.

## The protocol, version 1

One JSON object per line. The worker writes to stdout and reads from stdin. Stderr is kept for the log, but only
the last 50 lines and the first 300 characters of each. Job IDs come from the server and are never reused.

| Direction | Message | Rule |
|---|---|---|
| worker → server | `{"type":"ready","protocol":1}` | The first line, within 5 s, or the worker isn't used |
| server → worker | `{"type":"start","job":"job-1","input":{"clip":"/abs/clip.mp4","duration":8.0},"settings":{…}}` | One job at a time. The input is only what this job needs, and the length is the server's own measurement |
| worker → server | `{"type":"progress","job":"job-1","done":0.5}` | 0 to 1, never going back |
| worker → server | `{"type":"result","job":"job-1","proposals":[{"start":2.0,"end":2.5,"label":"event"}]}` | Ends the job. At most 1,000 proposals; `end` is optional |
| worker → server | `{"type":"error","job":"job-1","message":"…"}` | Ends the job. The message is cut to 200 characters |
| server → worker | `{"type":"cancel","job":"job-1"}` | The worker answers `cancelled` within 2 s, or it is killed |
| worker → server | `{"type":"cancelled","job":"job-1"}` | Ends a cancelled job |
| | stdin closes | The worker exits: when the server goes, so does the worker |

| When the worker… | The server |
|---|---|
| Is silent for 10 s during a job, or the job passes 10 minutes | Cancels it, then kills the worker if needed. The job timed out |
| Exits | Fails the job. The next job starts a new worker |
| Has started 4 times within a minute | Leaves it off until that minute is over |
| Writes something that isn't a message, a line over 256 KB, more than 10,000 messages in a job, progress out of order, `ready` twice, or a line about a job it wasn't given | Kills it and fails the job |
| Writes about a job that is already over (a late or second answer) | Ignores the line and logs it |
| Sends a result after being cancelled | Ignores the result. The job stays cancelled |
| Proposes a time outside the clip, an end before its start, an empty or long label, or the same moment twice | Refuses that proposal and says why. The rest stand |

Proposals are only proposals. They wait in a review list, where the same moment from a repeated job is listed
once. Confirming one hands it to the server's own edit path. This trial never writes a moment.

The worker starts in a folder of its own, with no environment, in its own process group, so killing it also
kills whatever it started. Nothing else limits it: see [findings](../../docs/findings.md#15-plugin-work-in-a-supervised-process).
