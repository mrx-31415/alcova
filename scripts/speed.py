#!/usr/bin/env python3
"""How fast a program is with a library of your own: scripts/speed.py PROGRAM DATA [SCENES]

Works on a copy of DATA's database, and only reads the videos. Prints numbers, never names. With SCENES it also makes the
pictures of that many scenes again, in a folder of its own. Takes about 20 minutes, mostly pauses: a computer remembers files on
a NAS for up to a minute, and scans that follow each other would look faster than they are in real use.
"""
import http.client, json, os, random, sqlite3, statistics, subprocess, sys, tempfile, time

program, data = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
sample = int(sys.argv[3]) if len(sys.argv) > 3 else 0
PORT, ROUNDS, PAUSE = 8655, 5, 90
random.seed(1)

def show(what, took):
    took = sorted(took)
    print(f'{what:44} median {statistics.median(took):8.1f} ms   95% {took[int(len(took) * .95)]:8.1f}   worst {took[-1]:8.1f}   ({len(took)})', flush=True)

with tempfile.TemporaryDirectory() as folder:
    at = os.path.join(folder, 'alcova.db')
    with sqlite3.connect(f'file:{data}/alcova.db?mode=ro', uri=True) as a, sqlite3.connect(at) as b: a.backup(b)
    def db(q, *v):
        c = sqlite3.connect(at, timeout=30)
        try:
            with c: return c.execute(q, v).fetchall()
        finally: c.close()
    subprocess.run([program, '--data', folder, 'openapi'], stdout=subprocess.DEVNULL, check=True)

    def start():
        t = time.time()
        p = subprocess.Popen([program, '--data', folder, 'serve', '--listen', f'127.0.0.1:{PORT}'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        while True:
            try: ask('GET', '/status'); return p, (time.time() - t) * 1000
            except OSError:
                if p.poll() is not None: sys.exit('the server stopped')
                time.sleep(.005)
    line = None
    def ask(method, path, body=None):
        """The answer, and how long it took as a program on the same computer sees it."""
        global line
        line = line or http.client.HTTPConnection('127.0.0.1', PORT, timeout=120)
        t = time.perf_counter()
        try:
            line.request(method, '/api/v1' + path, json.dumps(body) if body is not None else None, {'content-type': 'application/json', 'origin': f'http://127.0.0.1:{PORT}'})
            r = line.getresponse(); b = r.read()
        except (OSError, http.client.HTTPException) as e: line = None; raise OSError(e)
        took = (time.perf_counter() - t) * 1000
        if r.status >= 300: sys.exit(f'{method} {path}: {r.status} {b[:300]}')
        return (json.loads(b) if b else None), took
    def stop(p):
        global line
        line = None; p.terminate(); p.wait()

    p, _ = start(); stop(p)    # brings the copy up to date, which isn't what is measured
    db('DELETE FROM jobs')
    for k, v in [('check', '"never"'), ('paused', 'false')]: db('INSERT OR REPLACE INTO server_settings VALUES(?,?)', k, v)
    starts = []
    for _ in range(5): p, t = start(); starts.append(t); stop(p)
    p, _ = start()
    try:
        n = lambda q: db(q)[0][0]
        print(f"{n('SELECT count(*) FROM scenes')} scenes, {n('SELECT count(*) FROM files')} files in {n('SELECT count(*) FROM folders')} folders, {n('SELECT count(*) FROM performers')} performers, {n('SELECT count(*) FROM scene_tags')} tags on scenes; {os.cpu_count()} threads")
        show('Start, until it answers', starts)
        tags = [i for i, in db('SELECT tag_id FROM scene_tags GROUP BY 1 HAVING count(*)>50')]
        people = [i for i, in db('SELECT performer_id FROM scene_performers GROUP BY 1 HAVING count(*)>3')]
        words = sorted({w for t, in db('SELECT title FROM scenes WHERE title IS NOT NULL') for w in t.lower().split() if w.isalpha() and len(w) > 3})
        one = lambda: {'field': 'tags', 'op': 'any', 'value': [random.choice(tags)], 'children': True}
        page = lambda **q: {'sort': 'date', 'desc': True, 'limit': 60, **q}
        some = lambda: {'all': [one(), {'not': one()}, {'field': 'duration', 'op': 'gte', 'value': random.randrange(60, 1800)}, {'field': 'height', 'op': 'gte', 'value': 720}]}
        KINDS = [('A page of 60 scenes, anywhere in the list', '/scenes/query', lambda: page(sort=random.choice(['date', 'title', 'created_at', 'duration']), offset=random.randrange(20000))),
                 ('With one tag and the tags below it', '/scenes/query', lambda: page(filter=one())),
                 ('With four conditions', '/scenes/query', lambda: page(filter=some())),
                 ('With a performer', '/scenes/query', lambda: page(filter={'field': 'performers', 'op': 'any', 'value': [random.choice(people)]})),
                 ('Searching for a word', '/scenes/query', lambda: page(q=random.choice(words))),
                 ('Searching for the start of a word', '/scenes/query', lambda: page(q=random.choice(words)[:3])),
                 ('Counts beside the filters', '/scenes/filter-lists', lambda: {'filter': one(), 'lists': [{'list': l, 'limit': 12} for l in ('tags', 'performers', 'performers.tags', 'studio', 'collections', 'folder')]}),
                 ('Every count there is, for programs', '/scenes/facets', lambda: {'filter': one(), 'limit': 5000})]
        for what, path, make in KINDS:
            show(what, [ask('POST', path, make())[1] for _ in range(200)])
        ids = [i for i, in db('SELECT id FROM scenes ORDER BY random() LIMIT 200')]
        show('Everything about one scene', [ask('GET', f'/scenes/{i}')[1] for i in ids])
        status = dict(l.split(':', 1) for l in open(f'/proc/{p.pid}/status')) if os.path.exists('/proc') else {}
        print('Memory', status.get('VmRSS', '?').strip(), flush=True)

        # The first scan finds what is new since the copy; that isn't what is measured. Nothing of it is read.
        def scan(mode):
            before = n('SELECT count(*) FROM scans')
            db("INSERT INTO jobs(kind,options,priority,created_at) VALUES('scan',?,90,0)", json.dumps({'mode': mode, 'path': None, 'force': False}))
            ask('GET', '/settings'); ask('PATCH', '/settings', {'power': 'all'})    # wakes the queue
            while n('SELECT count(*) FROM scans') == before: time.sleep(.2)
            db("DELETE FROM jobs WHERE kind<>'scan' AND state='waiting'")
            return db('SELECT took_ms,found,error FROM scans ORDER BY id DESC LIMIT 1')[0]
        first = scan('full'); print('First scan', first[0], 'ms', first[1], first[2] or '', flush=True)
        for mode in ('quick', 'full'):
            took = []
            for _ in range(ROUNDS):
                time.sleep(PAUSE); r = scan(mode); took.append(r[0])
            show(f'Scan, nothing new, {mode}', took); print('   ', r[1], r[2] or '', flush=True)

        if sample:
            db("DELETE FROM jobs"); time.sleep(3)
            some = db("SELECT s.id,f.duration,f.size FROM scenes s JOIN files f ON f.id=s.file_id WHERE f.missing_since IS NULL AND f.duration>60 ORDER BY random() LIMIT ?", sample)
            took = []
            for i, _, _ in some:
                db("INSERT INTO jobs(kind,item,priority,created_at) VALUES('pictures',?,90,0)", i); t = time.time(); ask('PATCH', '/settings', {'power': 'all'})
                while db("SELECT 1 FROM jobs WHERE state<>'failed'"): time.sleep(.02)
                took.append((time.time() - t) * 1000)
            show('Cover, preview and timeline of one scene', took)
            print('    failed', n("SELECT count(*) FROM jobs WHERE state='failed'"), ' median length', round(statistics.median(d for _, d, _ in some) / 60), 'min, size', round(statistics.median(s for _, _, s in some) / 1e6), 'MB')
    finally: stop(p)
