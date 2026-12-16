#!/usr/bin/env python3
"""A plugin worker in plain Python: claims jobs, reports progress, resumes from checkpoints.

    worker.py NAME enqueue COUNT SECONDS   queue COUNT jobs lasting SECONDS each
    worker.py NAME work                    run them (start several for more at once)
"""
import json, os, pathlib, sys, time, urllib.error, urllib.request

URL = os.environ.get("STASHNEXT_URL", "http://127.0.0.1:8590") + "/api/v1"
TOKEN = os.environ.get("STASHNEXT_TOKEN") or (pathlib.Path(__file__).parent.parent / "data/token").read_text().strip()

def call(path, body):
    req = urllib.request.Request(URL + path, json.dumps(body).encode(), {"Authorization": f"Bearer {TOKEN}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        raw = r.read()
        return json.loads(raw) if raw else None

name, cmd = sys.argv[1:3]
if cmd == "enqueue":
    for _ in range(int(sys.argv[3])):
        call("/jobs", {"owner": name, "kind": "count", "lane": "cpu", "payload": {"seconds": int(sys.argv[4])}})
    sys.exit()

worker = f"{name}-{os.getpid()}"
while True:
    try:
        job = call("/jobs/claim", {"owner": name, "worker": worker, "lease_s": 10})["job"]
        if not job:
            time.sleep(1)
            continue
        total, start = job["payload"]["seconds"], (job["checkpoint"] or {}).get("at", 0)
        print(f"{worker}: job {job['id']} from {start}/{total}", flush=True)
        for i in range(start, total):
            time.sleep(1)  # the real work goes here
            if call(f"/jobs/{job['id']}/heartbeat", {"worker": worker, "lease_s": 10, "progress": (i + 1) / total, "message": f"{i + 1} of {total}", "checkpoint": {"at": i + 1}})["stop"]:
                call(f"/jobs/{job['id']}/fail", {"worker": worker, "message": "stopped"})
                break
        else:
            call(f"/jobs/{job['id']}/complete", {"worker": worker, "message": f"counted to {total}"})
    except urllib.error.HTTPError as e:
        print(f"{worker}: {e.code} {e.read().decode()}", flush=True)
        time.sleep(1)
    except OSError as e:  # the server is restarting; the lease keeps the job ours for a while
        print(f"{worker}: {e}", flush=True)
        time.sleep(1)
