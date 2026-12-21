"""A worker on another computer: takes one plugin's jobs from an Alcova server and runs them with the plugin itself.

The plugin is the same folder Alcova would run, speaking protocol 1 over stdin and stdout. This program is the
server's stand-in for it: it asks for a job, fetches the job's photo, starts the job, passes progress on, and hands
back the clip. The plugin never learns that the server is elsewhere.

usage: python3 worker.py --server http://192.0.2.10:8600 --key-file worker.key --plugin path/to/plugin [--wait 15]

The key comes from the plugin's page in Alcova, under "Where it runs". Only the standard library is needed.
"""
import argparse
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

# Progress renews the lease, which holds 60 s. A plugin that is quiet longer, such as one loading its models, still
# keeps it: the last progress is sent again after this long.
HEARTBEAT = 20
# At most this often otherwise, so a chatty plugin doesn't flood the server.
EVERY = 1.0


class Gone(Exception):
    """The server no longer counts this job as ours: drop it."""


class Server:
    def __init__(self, base, key):
        self.base, self.key = base.rstrip('/'), key

    def ask(self, method, path, body=None, raw=None, kind='application/json'):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        r = urllib.request.Request(self.base + path, data=data, method=method,
                                   headers={'authorization': f'Worker {self.key}', 'content-type': kind})
        try:
            with urllib.request.urlopen(r, timeout=60) as a:
                out = a.read()
                return a.status, (json.loads(out) if out and a.headers.get_content_type() == 'application/json' else out)
        except urllib.error.HTTPError as e:
            if e.code == 410:
                raise Gone from None
            detail = e.read()[:300].decode(errors='replace')
            return e.code, detail


class Plugin:
    """The plugin's own program, started once and kept for the next job, as Alcova keeps it."""

    def __init__(self, folder):
        self.folder = os.path.abspath(folder)
        manifest = open(os.path.join(self.folder, 'plugin.toml')).read()
        self.command = re.search(r'^command\s*=\s*"([^"/\\]+)"', manifest, re.M).group(1)
        self.proc = None

    def start(self):
        work = os.path.join(self.folder, 'work')
        os.makedirs(work, exist_ok=True)
        self.proc = subprocess.Popen([os.path.join(self.folder, self.command)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     env={}, cwd=work, text=True)
        self.lines = queue.Queue()
        threading.Thread(target=self._read, args=(self.proc, self.lines), daemon=True).start()
        ready = self.next(timeout=30)
        if not ready or ready.get('type') != 'ready' or ready.get('protocol') != 1:
            raise RuntimeError(f'the plugin did not say it was ready: {ready}')

    @staticmethod
    def _read(proc, lines):
        for line in proc.stdout:
            try:
                lines.put(json.loads(line))
            except ValueError:
                lines.put({'type': 'garbage', 'line': line[:200]})
        lines.put(None)

    def alive(self):
        return self.proc is not None and self.proc.poll() is None

    def say(self, m):
        self.proc.stdin.write(json.dumps(m) + '\n')
        self.proc.stdin.flush()

    def next(self, timeout):
        try:
            return self.lines.get(timeout=timeout)
        except queue.Empty:
            return {'type': 'quiet'}

    def stop(self):
        if self.alive():
            self.proc.stdin.close()
            try:
                self.proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.proc.kill()


def run(server, plugin, job, n):
    """One job, from the photo to the server's answer. Returns what happened, for the log."""
    lease = '/work/' + job['lease']
    folder = os.path.join(plugin.folder, 'work', f'remote-{n}')
    shutil.rmtree(folder, ignore_errors=True)
    out = os.path.join(folder, 'out')
    os.makedirs(out)
    _, photo = server.ask('GET', lease + '/photo')
    with open(os.path.join(folder, 'photo'), 'wb') as f:
        f.write(photo)
    store = os.path.join(plugin.folder, 'store')
    os.makedirs(store, exist_ok=True)
    try:
        if not plugin.alive():
            plugin.start()
        inp = dict(job['input'], photo=os.path.join(folder, 'photo'), out=out, store=store)
        plugin.say({'type': 'start', 'job': f'remote-{n}', 'input': inp, 'settings': job['settings']})
        done, sent, cancelled = 0.0, 0.0, False
        while True:
            m = plugin.next(timeout=HEARTBEAT)
            kind = m['type'] if m else 'closed'
            if kind in ('progress', 'quiet'):
                if kind == 'progress':
                    done = max(done, float(m['done']))
                    note = m.get('note')
                else:
                    note = None
                if kind == 'quiet' or note or time.time() - sent >= EVERY:
                    body = {'done': done} | ({'note': note} if note else {})
                    status, heard = server.ask('POST', lease + '/progress', body)
                    sent = time.time()
                    if status == 200 and heard['cancel'] and not cancelled:
                        plugin.say({'type': 'cancel', 'job': f'remote-{n}'})
                        cancelled = True
                continue
            if cancelled or kind == 'cancelled':
                return 'cancelled'
            if kind == 'result':
                media = m.get('media')
                if not media:
                    server.ask('POST', lease + '/end', {})
                    return 'nothing to make'
                name = os.path.basename(str(media.get('file', '')))
                with open(os.path.join(out, name), 'rb') as f:
                    status, answer = server.ask('PUT', lease + '/clip', raw=f.read(), kind='video/mp4')
                return 'clip kept' if status == 204 else f'clip refused ({status}): {answer}'
            if kind == 'error':
                server.ask('POST', lease + '/end', {'error': str(m.get('message', ''))[:200]})
                return 'error: ' + str(m.get('message', ''))[:200]
            # It closed, or wrote what isn't protocol: as Alcova would, stop it and fail the job.
            plugin.stop()
            server.ask('POST', lease + '/end', {'error': f'the plugin stopped ({kind})'})
            return f'the plugin stopped ({kind})'
    except Gone:
        # Lapsed or given to another: what the plugin makes now would be refused anyway.
        if plugin.alive():
            plugin.say({'type': 'cancel', 'job': f'remote-{n}'})
        return 'gone: the server gave the job to someone else'
    finally:
        shutil.rmtree(folder, ignore_errors=True)


def main():
    p = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    p.add_argument('--server', required=True)
    p.add_argument('--key-file', required=True)
    p.add_argument('--plugin', required=True)
    p.add_argument('--wait', type=float, default=15, help='seconds between asking when there is nothing to do')
    p.add_argument('--jobs', type=int, default=0, help='stop after this many jobs; 0 runs until stopped')
    a = p.parse_args()
    server = Server(a.server, open(a.key_file).read().strip())
    plugin = Plugin(a.plugin)
    n = 0
    try:
        while not a.jobs or n < a.jobs:
            try:
                status, job = server.ask('POST', '/api/v1/work/claim')
            except (urllib.error.URLError, OSError) as e:
                print(f'the server is out of reach ({e}); trying again', file=sys.stderr, flush=True)
                time.sleep(a.wait)
                continue
            if status == 204:
                time.sleep(a.wait)
                continue
            if status != 200:
                sys.exit(f'the server said no ({status}): {job}')
            n += 1
            t = time.time()
            what = run(Prefixed(server), plugin, job, n)
            print(f'job {n}: {what} after {time.time() - t:.1f} s', flush=True)
    finally:
        plugin.stop()


class Prefixed:
    """The server's work requests all live under /api/v1."""

    def __init__(self, s):
        self.s = s

    def ask(self, method, path, *args, **kw):
        return self.s.ask(method, '/api/v1' + path, *args, **kw)


if __name__ == '__main__':
    main()
