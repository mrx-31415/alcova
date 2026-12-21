"""The plugin inside a real Alcova server: the made-up library, a public-domain painting as one performer's photo,
the plugin turned on for that performer only, and the clip fetched the way the web app fetches it.

usage: python3 checks/in_alcova.py ALCOVA_PROGRAM [PORT]      (from experiments/14-moving-portraits, after plugin/setup.sh)
"""
import json
import os
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
REPO = os.path.dirname(os.path.dirname(HERE))


def main():
    program, port = os.path.abspath(sys.argv[1]), int(sys.argv[2]) if len(sys.argv) > 2 else 8671
    base = f'http://127.0.0.1:{port}/api/v1'

    def ask(method, path, body=None, raw=None, kind='application/json'):
        data = raw if raw is not None else (json.dumps(body).encode() if body is not None else None)
        r = urllib.request.Request(base + path, data=data, method=method,
                                   headers={'content-type': kind, 'origin': f'http://127.0.0.1:{port}'})
        with urllib.request.urlopen(r) as a:
            out = a.read()
            return json.loads(out) if a.headers.get_content_type() == 'application/json' and out else out

    with tempfile.TemporaryDirectory() as d:
        lib = os.path.join(d, 'library')
        subprocess.run([sys.executable, os.path.join(REPO, 'server/fixtures/library.py'), program, lib], check=True, stdout=subprocess.DEVNULL)
        data = os.path.join(lib, 'data')
        # a copy, as Alcova writes media/, store/ and work/ into the plugin's folder; the big parts are linked
        import shutil
        here, there = os.path.join(HERE, 'plugin'), os.path.join(data, 'plugins', 'moving-portraits')
        shutil.copytree(here, there, ignore=shutil.ignore_patterns('venv', 'models', 'smile', 'media', 'store', 'work', '__pycache__'))
        for big in ('venv', 'models', 'smile'):
            if os.path.exists(os.path.join(here, big)):
                os.symlink(os.path.join(here, big), os.path.join(there, big))
        log = open(os.path.join(d, 'log'), 'w')
        server = subprocess.Popen([program, '--data', data, 'serve', '--listen', f'127.0.0.1:{port}'], stdout=log, stderr=log)
        try:
            for _ in range(100):
                try:
                    ask('GET', '/status')
                    break
                except OSError:
                    time.sleep(0.2)
            import re
            for _ in range(50):
                code = re.search(r'#/setup/(\S+)', open(os.path.join(d, 'log')).read())
                if code:
                    break
                time.sleep(0.2)
            # set up without a password, so this check needs no session
            ask('POST', '/setup', {'code': code.group(1), 'name': 'Robin'})
            one = ask('POST', '/performers/query', {'limit': 1, 'sort': 'name'})['items'][0]
            with open(os.path.join(HERE, 'portraits', 'mona-lisa.jpg'), 'rb') as f:
                ask('PUT', f'/performers/{one["id"]}/picture', raw=f.read(), kind='image/jpeg')
            plugins = ask('GET', '/plugins')
            print('listed:', [(p['id'], p['state'], p['problem']) for p in plugins])
            ask('PUT', '/plugins/moving-portraits', {'selection': {'query': {'q': one['name'], 'sort': 'name'}, 'limit': 1}})
            t = time.time()
            p = ask('PUT', '/plugins/moving-portraits', {'on': True})
            print('on, granted:', p['granted'])
            clip = None
            while time.time() - t < 120 and clip is None:
                time.sleep(0.5)
                clip = ask('GET', f'/performers/{one["id"]}')['clip']
            if clip is None:
                print(open(os.path.join(d, 'log')).read()[-3000:])
                sys.exit('no clip in two minutes')
            print(f'clip after {time.time() - t:.1f} s:', clip)
            body = ask('GET', clip['src'][len('/api/v1'):])
            path = os.path.join(d, 'got.mp4')
            with open(path, 'wb') as f:
                f.write(body)
            probe = json.loads(subprocess.run(['ffprobe', '-v', 'error', '-show_streams', '-show_format', '-of', 'json', path], capture_output=True, check=True).stdout)
            v = probe['streams'][0]
            print(f'served: {len(body) // 1024} KB, {v["codec_name"]} {v["width"]}x{v["height"]} {v["pix_fmt"]}, '
                  f'{float(probe["format"]["duration"]):.2f} s at {v["r_frame_rate"]}, streams {len(probe["streams"])}')
            p = ask('GET', '/plugins')[0]
            print(f'plugin: {p["media"]} clip, {p["media_bytes"] // 1024} KB kept, store {p["store_bytes"] // 1024} KB')
        finally:
            server.terminate()
            server.wait()


if __name__ == '__main__':
    main()
