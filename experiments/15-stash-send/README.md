# Sending changes back to Stash

For [H7](https://github.com/mrx-31415/alcova/issues/23): how Alcova could send what changed here back to a connected
Stash without overwriting anything, losing a change or sending one twice. A prototype, not the build: nothing in the
server writes to Stash. Findings in [`docs/findings.md`](../../docs/findings.md#17-sending-changes-back-to-stash).

| File | What it is |
|---|---|
| [`send.py`](send.py) | The protocol: what to send, a dry run, sending with a journal and a read-back, and retrying. |
| [`stash_writable.py`](stash_writable.py) | A made-up Stash that can be written to, with Stash's names for the reads and writes, and switches for each failure. |
| [`test_send.py`](test_send.py) | Each case offline: a rename, a value changed in Stash meanwhile, a reused id, a lost key, a lost answer that did or didn't land, a refusal, a batch that fails halfway, plays, ratings, undo. |
| [`report.py`](report.py) | The dry run from a real Alcova, after a copy and a few edits on both sides; [`report.md`](report.md) is its output. |

```sh
cd experiments/15-stash-send
python3 -m unittest test_send.py -v
python3 report.py ../../target/release/alcova > report.md   # a build with sync (#87)
```

Only Python's standard library. Everything runs on loopback with invented names; no real Stash is asked.
