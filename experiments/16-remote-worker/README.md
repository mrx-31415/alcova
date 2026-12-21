# Plugin work on another computer

A plugin's heavy jobs taken by a worker elsewhere, such as a computer with a graphics card that is only sometimes on.
A trial for [X12](https://github.com/mrx-31415/alcova/issues/101), on the server side built into Alcova (see
[Workers on other computers](../../docs/v1/plugin-media.md#workers-on-other-computers)). Findings:
[section 18](../../docs/findings.md#18-plugin-work-on-another-computer).

| | |
|---|---|
| [`worker.py`](worker.py) | The worker. It runs a plugin's own folder unchanged, as Alcova would, and talks to Alcova over HTTP. Standard library only |
| [`check.py`](check.py) | The moving-portraits plugin of experiment 14 behind a worker, with a real Alcova on loopback: a job done elsewhere, then a worker killed mid-job |

The server's own tests play the worker too (`server/src/plugin_tests.rs`): claim, progress, a lost lease, a late and a
second clip, clips too large, unreadable or with sound, and a key used for anything but its plugin's jobs.

## Running a worker

On the plugin's page in Alcova, under **Where it runs**, choose *Elsewhere* or *Either* and **Add worker machine**. Copy the
key it shows into a file on that computer, next to a copy of the plugin's folder with its environment set up
(for experiment 14: `plugin/setup.sh`), and run:

```sh
python3 worker.py --server http://192.0.2.10:8600 --key-file worker.key --plugin path/to/plugin
```

It asks for work every 15 seconds while there is none. The plugin keeps its own store on that computer.

## The check

```sh
cd experiments/16-remote-worker
python3 check.py ../../target/release/alcova      # needs experiment 14's plugin set up; about three minutes
```
