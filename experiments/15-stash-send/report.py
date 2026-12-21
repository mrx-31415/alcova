"""The dry run H7 asks for, from a real Alcova: python3 report.py PATH_TO_ALCOVA > report.md
It sets up a new server in a temporary folder, copies the made-up Stash from test_send.py from its database file, then
in Alcova renames a tag, retitles a scene and rates another, while in Stash the retitled scene gets another title too.
Then it shows what sending back would do, reading Alcova's database and asking the writable made-up Stash, and checks
that Stash's database is byte for byte as it was. Needs a build that keeps Alcova in sync with Stash (#87)."""
import hashlib, json, os, socket, sqlite3, subprocess, sys, tempfile, time, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import send
from test_send import KEY, made_up_stash

HERE = os.path.dirname(os.path.abspath(__file__))

def free():
    with socket.socket() as s: s.bind(('127.0.0.1', 0)); return s.getsockname()[1]

def main(program):
    with tempfile.TemporaryDirectory() as d:
        db = os.path.join(d, 'stash.sqlite')
        made_up_stash(db)
        with sqlite3.connect(db) as c: c.execute('INSERT INTO schema_migrations VALUES(86)')
        port = free()
        server = subprocess.Popen([program, '--data', os.path.join(d, 'alcova'), 'serve', '--listen', f'127.0.0.1:{port}'], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        fake = subprocess.Popen([sys.executable, os.path.join(HERE, 'stash_writable.py'), '0', db, KEY], stdout=subprocess.PIPE, text=True)
        try:
            stash_url = f'http://127.0.0.1:{fake.stdout.readline().strip()}'
            code = next(l for l in server.stdout if '#/setup/' in l).strip().rsplit('/', 1)[1]
            base = f'http://127.0.0.1:{port}/api/v1'
            def ask(method, path, body=None):
                r = urllib.request.Request(base + path, json.dumps(body).encode() if body is not None else None, {'content-type': 'application/json', 'origin': f'http://127.0.0.1:{port}'}, method=method)
                with urllib.request.urlopen(r, timeout=30) as a: raw = a.read()
                return json.loads(raw) if raw else None
            ask('POST', '/setup', {'code': code, 'name': 'Robin'})
            ask('PUT', '/stash', {'database': db})
            ask('POST', '/stash/copy', {'folders': [], 'library': 'From Stash', 'leave': []})
            for _ in range(300):
                s = ask('GET', '/stash')
                if (s.get('copy') or {}).get('state') in ('done', 'failed'): break
                time.sleep(0.2)
            assert s['copy']['state'] == 'done', s['copy']
            alc_path = os.path.join(d, 'alcova', 'alcova.db')
            link = lambda kind, sid: sqlite3.connect(f'file:{alc_path}?mode=ro', uri=True).execute('select item from stash_links where kind=? and stash_id=?', (kind, sid)).fetchone()[0]
            ask('PATCH', f"/tags/{link('tag', '1')}", {'name': 'Beach day'})
            ask('PATCH', f"/scenes/{link('scene', '2')}", {'title': 'Windy Evening'})
            ask('PUT', f"/me/ratings/scene/{link('scene', '1')}", {'rating': 80})
            with sqlite3.connect(db) as c: c.execute("UPDATE scenes SET title='Windy Night' WHERE id=2")
            before = hashlib.sha256(open(db, 'rb').read()).hexdigest()

            alc = sqlite3.connect(f'file:{alc_path}?mode=ro', uri=True)
            name = alc.execute('select distinct stash from stash_links').fetchone()[0]
            owner = alc.execute("select id from people where role='admin' order by id limit 1").fetchone()[0]
            with sqlite3.connect(db) as c:  # what the build would keep in stash_links when it links an item
                born = {(k, str(i)): t for k, table in (('tag', 'tags'), ('performer', 'performers'), ('scene', 'scenes')) for i, t in c.execute(f'select id,created_at from {table}')}
            results = send.dry_run(send.Stash(stash_url, KEY), send.plan(alc, name, owner, since=int(time.time()), born=born))
            writes = json.loads(urllib.request.urlopen(stash_url + '/_control').read())['writes']
            after = hashlib.sha256(open(db, 'rb').read()).hexdigest()
            print('# Dry run: sending back to the made-up Stash\n')
            print('In Alcova, after a copy: the tag "Beach" renamed to "Beach day", the scene "Windy Morning" retitled "Windy Evening", and "Golden Morning" rated 80.')
            print('In Stash meanwhile: "Windy Morning" retitled "Windy Night".\n')
            print(send.report(results))
            print(f'\nWrites to Stash: {writes}. Stash\'s database unchanged by the dry run: {"yes" if before == after else "NO"}.')
            return 0 if writes == 0 and before == after else 1
        finally:
            for p in (server, fake): p.kill(); p.wait(); p.stdout.close()

if __name__ == '__main__': sys.exit(main(os.path.abspath(sys.argv[1])))
