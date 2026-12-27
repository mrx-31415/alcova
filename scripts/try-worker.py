#!/usr/bin/env python3
"""Can this computer be a worker machine? python3 scripts/try-worker.py PROGRAM
Starts a server with the made-up library, runs the setup line it shows, and has a small plugin in Python do a job. Then the
worker is killed and has to come back, does another job, and is removed. Works on Linux, Mac and Windows. Fetches uv and a
Python from the internet, as a new worker does. Installs a real service or login item, so it only runs in CI, or with
ALCOVA_WORKER_NO_SERVICE=1 and in a folder of its own."""
import http.cookiejar, json, os, re, shutil, signal, socket, subprocess, sys, tempfile, time, urllib.request as u
windows, mac = os.name == 'nt', sys.platform == 'darwin'
service = bool(os.environ.get('CI'))
program = os.path.abspath(sys.argv[1])
folder = tempfile.mkdtemp()
env = dict(os.environ)
if not service: env |= {'ALCOVA_WORKER_NO_SERVICE': '1', 'ALCOVA_WORKER_HOME': os.path.join(folder, 'worker')}
home = env.get('ALCOVA_WORKER_HOME') or (os.path.join(env['LOCALAPPDATA'], 'alcova-worker') if windows else os.path.expanduser('~/.local/share/alcova-worker'))
lib = os.path.join(folder, 'lib')
subprocess.run([sys.executable, os.path.join(os.path.dirname(os.path.abspath(__file__)), '../server/fixtures/library.py'), program, lib], check=True, stdout=subprocess.DEVNULL)

# The package has a script for the shell and one in Python, as a plugin for every system would.
plugin = os.path.join(lib, 'data', 'plugins', 'made-up')
os.makedirs(plugin)
FILES = {
    'plugin.toml': 'manifest = 1\nid = "made-up"\nname = "Made up"\nversion = "1.0.0"\nprotocol = 1\ncommand = "run"\nruntime = "python-3.12"\nsetup = "setup.sh"\nadds = ["moments"]\nreads = ["scene.video"]\n',
    'run': '#!/bin/sh\nhere=$(cd "$(dirname "$0")" && pwd)\nexec "$here/venv/bin/python" -u "$here/run.py"\n',
    'setup.sh': '#!/bin/sh\nset -eu\ncd "$(dirname "$0")"\nvenv/bin/python setup.py\n',
    'setup.py': 'import subprocess, sys\nsubprocess.run([sys.executable, "-m", "pip", "--version"], check=True)\nopen("prepared", "w").write(sys.version)\n',
    'run.py': '''import json, os, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
say = lambda **m: print(json.dumps(m), flush=True)
say(type="ready", protocol=1)
# Something it started, which has to end with it.
child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(600)"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
open(os.path.join(here, "child"), "w").write(str(child.pid))
for line in sys.stdin:
    m = json.loads(line)
    if m["type"] != "start": continue
    say(type="progress", job=m["job"], done=0.5, note="Looking")
    size = os.path.getsize(m["input"]["video"])
    ok = size > 1000 and os.path.exists(os.path.join(here, "prepared")) and sys.prefix != sys.base_prefix
    say(type="result", job=m["job"], moments=[{"label": "jümp" if ok else "wrong", "start": 1, "end": 2, "sure": 0.9}])
''',
}
for name, text in FILES.items():
    with open(os.path.join(plugin, name), 'w', encoding='utf-8', newline='\n') as f: f.write(text)
    if '.' not in name or name.endswith('.sh'): os.chmod(os.path.join(plugin, name), 0o755)

with socket.socket() as s: s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]
at = f'http://127.0.0.1:{port}'
log = open(os.path.join(folder, 'log'), 'w+')
server = subprocess.Popen([program, '--data', os.path.join(lib, 'data'), 'serve', '--listen', f'127.0.0.1:{port}'], stdout=log, stderr=subprocess.STDOUT)
said = lambda: open(log.name, encoding='utf-8', errors='replace').read()
web = u.build_opener(u.ProxyHandler({}), u.HTTPCookieProcessor(http.cookiejar.CookieJar()))
def ask(path, body=None, method=None):
    r = u.Request(at + '/api/v1' + path, json.dumps(body).encode() if body is not None else None, {'content-type': 'application/json', 'origin': at}, method=method)
    b = web.open(r, timeout=60).read()
    return json.loads(b) if b else None
def until(what, f, seconds):
    end = time.time() + seconds
    while time.time() < end:
        try:
            if v := f(): return v
        except OSError: pass
        time.sleep(.5)
    sys.exit(f'{what}: not within {seconds} s')
def runs(pid):
    if windows: return str(pid) in subprocess.run(['tasklist', '/FI', f'PID eq {pid}', '/NH'], capture_output=True, text=True).stdout
    return subprocess.run(['ps', '-o', 'stat=', '-p', str(pid)], capture_output=True, text=True).stdout.strip()[:1] not in ('', 'Z')
def workers():
    """The worker's own process, by its command line."""
    if windows:
        out = subprocess.run(['powershell', '-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name like 'alcova%'\" | ? { $_.CommandLine -match 'worker work' } | % { $_.ProcessId }"], capture_output=True, text=True).stdout
        return [int(p) for p in out.split()]
    out = subprocess.run(['ps', '-axo', 'pid=,command='], capture_output=True, text=True).stdout
    return [int(l.split()[0]) for l in out.splitlines() if home in l and 'worker' in l and 'ps -axo' not in l and '/plugins/' not in l]
def find(scene):
    ask(f'/scenes/{scene}/found/look', {})
    def there():
        failed = ask('/jobs')['failed']
        if failed: sys.exit(f'the job failed: {failed}')
        return ask(f'/scenes/{scene}/found')['moments']
    got = until(f'moments of scene {scene}', there, 60)
    assert got[0]['label'] == 'jümp', got
front = None
try:
    until('the server', lambda: ask('/status'), 30)
    ask('/setup', {'code': re.search(r'#/setup/(\S+)', said())[1], 'name': 'Robin', 'password': 'made-up password'})
    made = ask('/workers', {'name': 'This one'})
    line = f"irm '{at}{made['path']}?on=windows' | iex" if windows else f"curl -fsSL {at}{made['path']} | sh"
    shell = ['powershell', '-NoProfile', '-Command', line] if windows else ['sh', '-c', line]
    began = time.time()
    if service:
        # As in the README: it comes back to the prompt, and the worker goes on by itself.
        r = subprocess.run(shell, env=env, timeout=240, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors='replace') if not windows else subprocess.run(shell, env=env, timeout=240, stdin=subprocess.DEVNULL)
        print(r.stdout or ''); assert r.returncode == 0 and (windows or 'works by itself' in r.stdout), 'the setup line'
    else: front = subprocess.Popen(shell, env=env, stdin=subprocess.DEVNULL, start_new_session=not windows)
    me = lambda: ask('/workers')[0]
    until('joining', lambda: me()['joined'], 240)
    print(f'joined after {time.time() - began:.0f} s:', me()['system'])
    ask('/plugins/made-up', {'on': True, 'place': 'away', 'workers': [made['id']]}, 'PUT')
    until('getting the plugin ready', lambda: 'Needs attention' in (me()['state'] or '') or os.path.exists(os.path.join(home, 'plugins', 'made-up', '.package')), 240)
    assert 'Needs attention' not in (me()['state'] or ''), me()['state']
    find(1)
    print(f'first job done after {time.time() - began:.0f} s')
    child = int(open(os.path.join(home, 'plugins', 'made-up', 'child')).read())
    assert runs(child)
    if service:
        old = workers(); assert old, 'no worker is running'
        # Killed, it takes what it started with it, at least on Windows, and is started again.
        if windows: subprocess.run(['taskkill', '/F', '/PID', str(old[0])], check=True, stdout=subprocess.DEVNULL)
        else: os.kill(old[0], signal.SIGKILL)
        until('starting again', lambda: (new := workers()) and new[0] != old[0], 60)
        if windows: until('the end of what the plugin started', lambda: not runs(child), 20)
        find(2)
        print('killed, and works again')
        child = int(open(os.path.join(home, 'plugins', 'made-up', 'child')).read())
    ask(f"/workers/{made['id']}", method='DELETE')
    until('stopping once removed', lambda: not workers(), 90)
    until('the end of what the plugin started', lambda: not runs(child), 20)
    if service and windows: assert 'Alcova worker' not in subprocess.run(['reg', 'query', r'HKCU\Software\Microsoft\Windows\CurrentVersion\Run'], capture_output=True, text=True).stdout
    if service and mac: assert not os.path.exists(os.path.expanduser('~/Library/LaunchAgents/app.alcova.worker.plist'))
except BaseException:
    print('--- the server said\n' + said()[-6000:], file=sys.stderr)
    for f in ('worker.log', 'plugins/made-up/setup.log'):
        if os.path.exists(os.path.join(home, f)): print(f'--- {f}\n' + open(os.path.join(home, f), encoding='utf-8', errors='replace').read()[-3000:], file=sys.stderr)
    raise
finally:
    server.kill(); server.wait(); log.close()
    if front and front.poll() is None: front.kill()
    shutil.rmtree(folder, ignore_errors=True)
print('It works as a worker machine')
