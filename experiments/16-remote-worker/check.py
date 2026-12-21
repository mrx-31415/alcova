"""The moving-portraits plugin of experiment 14 on a worker "elsewhere", with a real Alcova server: here both run on
this computer and talk over loopback, as two computers would over a network.

1. The plugin runs only on the worker machine it picked. A worker takes the job, and the clip it hands back is checked and served.
2. A worker is killed mid-job. Its lease runs out, and with "either" the server makes the clip itself.

usage: python3 check.py ALCOVA_PROGRAM [PORT]   (from experiments/16-remote-worker, after ../14-moving-portraits/plugin/setup.sh)
"""
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
PLUGIN = os.path.join(REPO, 'experiments', '14-moving-portraits', 'plugin')
PORTRAITS = os.path.join(REPO, 'experiments', '14-moving-portraits', 'portraits')


def copy_plugin(to):
    """A copy of the plugin's own files, with its environment and models linked: Alcova and the worker each write
    their own work/ and store/ into theirs."""
    shutil.copytree(PLUGIN, to, ignore=shutil.ignore_patterns('venv', 'models', 'smile', 'media', 'store', 'work', '__pycache__'))
    for big in ('venv', 'models', 'smile'):
        if os.path.exists(os.path.join(PLUGIN, big)):
            os.symlink(os.path.realpath(os.path.join(PLUGIN, big)), os.path.join(to, big))


def main():
    program, port = os.path.abspath(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 8672
    base = f'http://127.0.0.1:{port}/api/v1'

    def ask(method, path, body=None, raw=None, kind='application/json'):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        r = urllib.request.Request(base + path, data=data, method=method, headers={'content-type': kind, 'origin': f'http://127.0.0.1:{port}'})
        with urllib.request.urlopen(r) as a:
            out = a.read()
            return json.loads(out) if a.headers.get_content_type() == 'application/json' and out else out

    def until(what, seconds, step=0.5):
        t = time.time()
        while time.time() - t < seconds:
            got = what()
            if got:
                return got, time.time() - t
            time.sleep(step)
        return None, time.time() - t

    with tempfile.TemporaryDirectory() as d:
        lib = os.path.join(d, 'library')
        subprocess.run([sys.executable, os.path.join(REPO, 'server/fixtures/library.py'), program, lib], check=True, stdout=subprocess.DEVNULL)
        data = os.path.join(lib, 'data')
        copy_plugin(os.path.join(data, 'plugins', 'moving-portraits'))
        elsewhere = os.path.join(d, 'elsewhere')
        copy_plugin(elsewhere)
        log = open(os.path.join(d, 'log'), 'w')
        server = subprocess.Popen([program, '--data', data, 'serve', '--listen', f'127.0.0.1:{port}'], stdout=log, stderr=log)
        workers = []

        def start_worker(key):
            with open(os.path.join(d, 'key'), 'w') as f:
                f.write(key)
            w = subprocess.Popen([sys.executable, '-I', os.path.join(HERE, 'worker.py'), '--server', f'http://127.0.0.1:{port}', '--key-file', os.path.join(d, 'key'),
                                  '--plugin', elsewhere, '--wait', '1'], stdout=open(os.path.join(d, 'worker.log'), 'a'), stderr=subprocess.STDOUT, start_new_session=True)
            workers.append(w)
            return w
        try:
            until(lambda: subprocess.run(['curl', '-sf', base + '/status'], capture_output=True).returncode == 0, 20, 0.2)
            code, _ = until(lambda: re.search(r'#/setup/(\S+)', open(os.path.join(d, 'log')).read()), 10, 0.2)
            ask('POST', '/setup', {'code': code.group(1), 'name': 'Robin'})
            one = ask('POST', '/performers/query', {'limit': 1, 'sort': 'name'})['items'][0]
            photo = lambda name: ask('PUT', f'/performers/{one["id"]}/picture', raw=open(os.path.join(PORTRAITS, name), 'rb').read(), kind='image/jpeg')
            photo('mona-lisa.jpg')
            ask('PUT', '/plugins/moving-portraits', {'place': 'away', 'selection': {'query': {'q': one['name'], 'sort': 'name'}, 'limit': 1}})
            made = ask('POST', '/workers', {'name': 'Elsewhere'})
            key = made['key']
            ask('PUT', '/plugins/moving-portraits', {'workers': [made['id']]})
            ask('PUT', '/plugins/moving-portraits', {'on': True})

            # 1. Only on its workers: nothing happens until one comes.
            time.sleep(8)
            print('before a worker comes:', [j['kind'] for j in ask('GET', '/jobs')['running']] or 'nothing running', '·',
                  [(w['kind'], w['count']) for w in ask('GET', '/jobs')['waiting']])
            t = time.time()
            start_worker(key)
            clip, took = until(lambda: ask('GET', f'/performers/{one["id"]}')['clip'], 180)
            assert clip, open(os.path.join(d, 'worker.log')).read()[-2000:]
            got = os.path.join(d, 'got.mp4')
            with open(got, 'wb') as f:
                f.write(ask('GET', clip['src'][len('/api/v1'):]))
            probe = json.loads(subprocess.run(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-of', 'json', got], capture_output=True, check=True).stdout)
            v = probe['streams'][0]
            print(f'1. made elsewhere in {took:.1f} s (models loaded on the first job): {os.path.getsize(got) // 1024} KB, {v["codec_name"]} {v["width"]}x{v["height"]}, {float(probe["format"]["duration"]):.2f} s')
            print('   worker says:', open(os.path.join(d, 'worker.log')).read().strip().splitlines()[-1])

            # 2. A new photo; the worker takes the job and is killed while it works.
            photo('pearl-earring.jpg')
            ask('PUT', '/plugins/moving-portraits', {'settings': {'strength': 0.9}})
            held, _ = until(lambda: any(w['job'] for w in ask('GET', '/workers')), 60, 0.2)
            assert held, 'the worker took no job'
            for w in workers:
                os.killpg(w.pid, signal.SIGKILL)
            killed = time.time()
            print('2. the worker was killed holding its job')
            print('   with "elsewhere" only, the job waits:', ask('GET', '/workers')[0]['job'] is not None and 'still held' or 'given back')
            ask('PUT', '/plugins/moving-portraits', {'place': 'either'})
            clip2, _ = until(lambda: (c := ask('GET', f'/performers/{one["id"]}')['clip']) and c['src'] != clip['src'] and c, 420, 2)
            assert clip2, open(os.path.join(d, 'log')).read()[-3000:]
            print(f'   made here instead, {time.time() - killed:.0f} s after the worker died: its lease ran out (60 s), the queue took it back,')
            print('   and the server waited for the worker to be gone two minutes before running it itself')
            failed = [f['error'] for f in ask('GET', '/jobs')['failed']]
            print('   failed jobs:', failed or 'none')
        finally:
            for w in workers:
                try:
                    os.killpg(w.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
            server.terminate()
            server.wait()


if __name__ == '__main__':
    main()
