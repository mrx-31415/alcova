#!/usr/bin/env python3
"""Shows what is being worked on, as it changes: scripts/dev.py DATA [PORT] [--fresh]

Screens reload by themselves when a file is saved. The server is built and started again when its code changes; if that
doesn't compile, the last one that did stays. Works on a copy of DATA in data/dev, so unfinished code can't harm the real
one; what is rated or changed there stays there. --fresh makes a new copy. Everyone on the network can open PORT (8601).
"""
import os, pathlib, shutil, signal, sqlite3, subprocess, sys, time

root = pathlib.Path(__file__).resolve().parent.parent
words = [a for a in sys.argv[1:] if a != '--fresh']
if not words: sys.exit(__doc__)
data, port, dev = pathlib.Path(words[0]).resolve(), int(words[1]) if len(words) > 1 else 8601, root / 'data/dev'
if data == dev: sys.exit('That is the copy itself')
inner = f'127.0.0.1:{port + 1}'

def copy():
    if dev.exists():
        if '--fresh' not in sys.argv: return
        shutil.rmtree(dev)
    dev.mkdir(parents=True, mode=0o700)
    with sqlite3.connect(f'file:{data}/alcova.db?mode=ro', uri=True) as a, sqlite3.connect(dev / 'alcova.db') as b:
        a.backup(b)
        # Looking for files and reading them is the real one's work. It can be turned on in here to work on it.
        if b.execute("SELECT 1 FROM sqlite_master WHERE name='jobs'").fetchone(): b.execute('DELETE FROM jobs')
        b.execute("INSERT OR REPLACE INTO server_settings VALUES('check','\"never\"')")
    if (data / 'config.toml').exists(): shutil.copy(data / 'config.toml', dev)
    # Pictures take no extra room as links. The server never changes one in place: it writes a new file and gives it the name.
    def link(a, b):
        try: os.link(a, b)
        except OSError: shutil.copy(a, b)
    for d in ('pictures', 'cache'):
        if (data / d).exists(): shutil.copytree(data / d, dev / d, copy_function=link)

def code():
    """When the server's code last changed."""
    files = [root / 'Cargo.toml', root / 'Cargo.lock', root / 'server/Cargo.toml', root / 'server/build.rs', root / 'server/compare/Cargo.toml']
    for d in ('server/src', 'server/compare/src', 'server/migrations', 'csrc'): files += (root / d).rglob('*')
    return max(f.stat().st_mtime_ns for f in files if f.is_file())

server = web = None
def stop(p):
    if p and p.poll() is None: p.terminate(); p.wait()
def build():
    t = time.time()
    if subprocess.run(['cargo', 'build', '-q', '-p', 'alcova'], cwd=root).returncode: print("dev: that doesn't compile yet; the last one stays", flush=True); return False
    print(f'dev: built in {time.time() - t:.1f} s', flush=True); return True
def start():
    # A copy of the program, as the next build replaces it while this one runs.
    program = dev / 'alcova-dev'; program.unlink(missing_ok=True); shutil.copy(root / 'target/debug/alcova', program)
    return subprocess.Popen([program, '--data', dev, 'serve', '--listen', inner, '--timings', '--announce-port', str(port)])

signal.signal(signal.SIGTERM, lambda *_: sys.exit())
try:
    copy()
    # The web app is built into the program, so there has to be one. What is shown comes from Vite.
    if not (root / 'server/web/dist').exists(): subprocess.run(['npm', 'run', '-s', 'build'], cwd=root / 'server/web', check=True)
    seen = code()
    if not build(): sys.exit(1)
    server = start()
    web = subprocess.Popen([root / 'server/web/node_modules/.bin/vite', '--host', '0.0.0.0', '--port', str(port), '--strictPort', '--clearScreen', 'false'], cwd=root / 'server/web', env={**os.environ, 'ALCOVA_SERVER': f'http://{inner}'})
    while web.poll() is None:
        time.sleep(.5)
        if (now := code()) != seen:
            time.sleep(.3)    # several files are often saved at once
            seen = code()
            if build(): stop(server); server = start()
except KeyboardInterrupt: pass
finally: stop(web); stop(server)
