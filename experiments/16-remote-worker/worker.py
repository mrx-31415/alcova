"""A worker machine: takes a plugin's jobs from an Alcova server and runs them with the plugin itself.

The plugin is the same folder Alcova would run, speaking protocol 1 over stdin and stdout. This program is the
server's stand-in for it: it asks for a job, fetches the files the job names (kept by hash, so each comes once),
starts the job, passes progress on, and hands back the files the plugin made and its result line. It knows no kinds
of job: the server's kind checks the result. The plugin never learns that the server is elsewhere.

usage: python3 worker.py --server http://192.0.2.10:8600 --key-file worker.key --plugin path/to/plugin [--wait 15]

The key comes from Alcova, under Background work, Worker machines. The plugin picks the machine on its own page. Only the standard library is needed.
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
# Files are fetched in parts of this size, so a large one carries on where it stopped.
PART = 8 << 20


class Gone(Exception):
    """The server no longer counts this job as ours: drop it."""


class Server:
    def __init__(self, base, key):
        self.base, self.key = base.rstrip('/'), key

    def ask(self, method, path, body=None, raw=None, kind='application/json', range=None):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        headers = {'authorization': f'Worker {self.key}', 'content-type': kind} | ({'range': range} if range else {})
        r = urllib.request.Request(self.base + path, data=data, method=method, headers=headers)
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
        # It asks only for this plugin's jobs: the machine may be picked by others it doesn't have.
        self.id = re.search(r'^id\s*=\s*"([^"]+)"', manifest, re.M).group(1)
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


def fetch(server, f, cache):
    """A file the job reads, kept under its hash. A part fetched earlier is carried on from where it stopped."""
    os.makedirs(cache, exist_ok=True)
    name = re.sub(r'[^0-9A-Za-z]', '', f['hash'])[:128]
    path = os.path.join(cache, name)
    if os.path.exists(path) and os.path.getsize(path) == f['bytes']:
        return path
    part = path + '.part'
    have = os.path.getsize(part) if os.path.exists(part) else 0
    while have < f['bytes']:
        upto = min(have + PART, f['bytes']) - 1
        status, body = server.ask('GET', f['url'], range=f'bytes={have}-{upto}')
        if status not in (200, 206) or not isinstance(body, bytes):
            raise RuntimeError(f'could not fetch a file of the job ({status})')
        if status == 200:
            have = 0
        with open(part, 'r+b' if have else 'wb') as out:
            out.seek(have)
            out.write(body)
        have += len(body)
    os.replace(part, path)
    return path


def run(server, plugin, job, n, cache):
    """One job, from its files to the server's answer. Returns what happened, for the log."""
    api = Prefixed(server)
    lease = '/work/' + job['lease']
    folder = os.path.join(plugin.folder, 'work', f'remote-{n}')
    shutil.rmtree(folder, ignore_errors=True)
    out = os.path.join(folder, 'out')
    os.makedirs(out)
    store = os.path.join(plugin.folder, 'store')
    os.makedirs(store, exist_ok=True)
    try:
        inp = dict(job['input'], out=out, store=store)
        for name, f in job['files'].items():
            inp[name] = fetch(server, f, cache)
        if not plugin.alive():
            plugin.start()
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
                    status, heard = api.ask('POST', lease + '/progress', body)
                    sent = time.time()
                    if status == 200 and heard['cancel'] and not cancelled:
                        plugin.say({'type': 'cancel', 'job': f'remote-{n}'})
                        cancelled = True
                continue
            if cancelled or kind == 'cancelled':
                return 'cancelled'
            if kind == 'result':
                # Everything it made goes back; the result line names what counts, and the server checks it.
                total = 0
                for name in sorted(os.listdir(out)):
                    path = os.path.join(out, name)
                    if not os.path.isfile(path) or name.endswith('.part') or '.part.' in name:
                        continue
                    total += os.path.getsize(path)
                    if total > job['most_bytes']:
                        break
                    with open(path, 'rb') as f:
                        status, answer = api.ask('PUT', f'{lease}/files/{name}', raw=f.read(), kind='application/octet-stream')
                    if status != 204:
                        return f'refused ({status}): {answer}'
                result = {k: v for k, v in m.items() if k not in ('type', 'job')}
                status, answer = api.ask('POST', lease + '/result', result)
                return 'result kept' if status == 204 else f'result refused ({status}): {answer}'
            if kind == 'error':
                api.ask('POST', lease + '/error', {'message': str(m.get('message', ''))[:200]})
                return 'error: ' + str(m.get('message', ''))[:200]
            # It closed, or wrote what isn't protocol: as Alcova would, stop it and fail the job.
            plugin.stop()
            api.ask('POST', lease + '/error', {'message': f'the plugin stopped ({kind})'})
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
    cache = os.path.join(plugin.folder, 'cache')
    n = 0
    try:
        while not a.jobs or n < a.jobs:
            try:
                status, job = server.ask('POST', '/api/v1/work/claim', {'plugins': [plugin.id]})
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
            what = run(server, plugin, job, n, cache)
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
