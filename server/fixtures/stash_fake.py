"""A made-up Stash for tests: python3 stash_fake.py PORT STASH_DATABASE [BLOBS_FOLDER] [KEY] [BACKUP]
It answers the questions Alcova asks Stash's web API from a Stash database file, such as the one library.py makes,
so a copy through the API can be compared with the move from the file. Port 0 picks a free one; the port is printed.
Without a key it asks for none. BACKUP is how it backs up its database for download: `sqlite` (the default), `slow` for
one that takes as long as a large Stash, or `none`. A download can be fetched once, as from Stash. Every name in its databases is invented.

It can also be written to, as Alcova does when it sends changes back: it reads one item by id and makes the changes
Stash's `tagUpdate`, `studioUpdate`, `performerUpdate`, `sceneUpdate`, `sceneMarkerUpdate`, `sceneAddPlay` and
`sceneAddO` make. `POST /_control` sets what goes wrong with the next write: `{"fault": "timeout_after"}` makes it but
answers too late, `timeout_before` answers too late without making it, `refuse` refuses it, `{"fault": "fail_after",
"n": 1}` fails every write after n more with 500, `{"key": "other"}` changes the key, `{"clear": true}` ends all
that. `GET /_control` says how many writes were made."""
import json, os, secrets, sqlite3, sys, tempfile, threading, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

port, database = int(sys.argv[1]), sys.argv[2]
blobs = sys.argv[3] if len(sys.argv) > 3 and sys.argv[3] else None
key = sys.argv[4] if len(sys.argv) > 4 else ''
backup_kind = sys.argv[5] if len(sys.argv) > 5 else 'sqlite'
downloads, lock = {}, threading.Lock()
control = {'fault': None, 'n': 0, 'writes': 0, 'failing': False}
LATE = float(os.environ.get('STASH_FAKE_LATE', '3'))
SVG = b'<svg xmlns="http://www.w3.org/2000/svg"/>'

# What it was told to skip, on the paths it knows.
# One that the browser tests run, and one that is gone.
BOXES = [dict(name='Made-up database', endpoint='http://127.0.0.1:8651/graphql', api_key='made-up-key'), dict(name='Gone database', endpoint='http://127.0.0.1:1/graphql', api_key='old-key')]
EXCLUDES = [r'~Orig.(?:mp4|mkv)$', r'^/data/private/', r'^/stash/private/', r'(?!no)thing']

def db():
    c = sqlite3.connect(f'file:{database}?mode=ro', uri=True)
    c.row_factory = sqlite3.Row
    return c

def date(d, p):
    if not d: return None
    return d[:4] if p == 2 else d[:7] if p == 1 else d

def page(rows, v):
    per, n = v.get('per', 25), v.get('page', 1)
    return rows if per < 0 else rows[(n - 1) * per:n * per]

def kids(c, kind, i):
    out = {'stash_ids': [dict(endpoint=r['endpoint'], stash_id=r['stash_id'], updated_at=r['updated_at']) for r in c.execute(f'select * from {kind}_stash_ids where {kind}_id=?', (i,))],
           'custom_fields': {r['field']: r['value'] for r in c.execute(f'select * from {kind}_custom_fields where {kind}_id=?', (i,))}}
    if kind != 'tag': out['urls'] = [r['url'] for r in c.execute(f'select url from {kind}_urls where {kind}_id=? order by position,url', (i,))]
    aliases = [r['alias'] for r in c.execute(f'select alias from {kind}_aliases where {kind}_id=?', (i,))]
    out['alias_list' if kind == 'performer' else 'aliases'] = aliases
    return out

def image(base, kind, i, blob, always=False):
    return f'{base}/{kind}/{i}/{"screenshot" if kind == "scene" else "image"}' + ('' if blob or always else '?default=true')

def scenes(c, base, v):
    rows = c.execute('select * from scenes order by id').fetchall()
    out = []
    for s in page(rows, v):
        i = s['id']
        files = []
        for f in c.execute('select f.*,v.*,d.path folder,x."primary" from scenes_files x join files f on f.id=x.file_id join video_files v on v.file_id=f.id join folders d on d.id=f.parent_folder_id where x.scene_id=? order by x."primary" desc,f.id', (i,)):
            prints = [dict(type=p['type'], value=format(p['fingerprint'] & 0xffffffffffffffff, '016x') if p['type'] == 'phash' else str(p['fingerprint'])) for p in c.execute('select * from files_fingerprints where file_id=?', (f['id'],))]
            files.append(dict(id=str(f['id']), path=f['folder'] + '/' + f['basename'], size=str(f['size']), mod_time=f['mod_time'], created_at=f['created_at'], zip_file_id=f['zip_file_id'], duration=f['duration'], video_codec=f['video_codec'],
                audio_codec=f['audio_codec'], format=f['format'], width=f['width'], height=f['height'], frame_rate=f['frame_rate'], bit_rate=f['bit_rate'], fingerprints=prints, parent_folder=dict(id=str(f['parent_folder_id']), path=f['folder'])))
        marks = [dict(id=str(m['id']), title=m['title'] or '', seconds=m['seconds'], end_seconds=m['end_seconds'], primary_tag=dict(id=str(m['primary_tag_id'])), created_at=m['created_at'], updated_at=m['updated_at'],
            tags=[dict(id=str(t['tag_id'])) for t in c.execute('select tag_id from scene_markers_tags where scene_marker_id=?', (m['id'],))]) for m in c.execute('select * from scene_markers where scene_id=? order by id', (i,))]
        out.append(dict(id=str(i), title=s['title'], code=s['code'], details=s['details'], director=s['director'], date=date(s['date'], s['date_precision']), production_date=date(s['production_date'], s['production_date_precision']),
            rating100=s['rating'], organized=bool(s['organized']), resume_time=s['resume_time'], play_duration=s['play_duration'], created_at=s['created_at'], updated_at=s['updated_at'],
            play_history=[r[0] for r in c.execute('select view_date from scenes_view_dates where scene_id=? order by rowid', (i,))], o_history=[r[0] for r in c.execute('select o_date from scenes_o_dates where scene_id=? order by rowid', (i,))],
            studio=dict(id=str(s['studio_id'])) if s['studio_id'] else None, tags=[dict(id=str(r[0])) for r in c.execute('select tag_id from scenes_tags where scene_id=?', (i,))],
            performers=[dict(id=str(r[0])) for r in c.execute('select performer_id from performers_scenes where scene_id=?', (i,))], paths=dict(screenshot=image(base, 'scene', i, s['cover_blob'], True)),
            files=files, scene_markers=marks, **kids(c, 'scene', i)))
    return dict(count=len(rows), scenes=out)

def performers(c, base, v):
    rows = c.execute('select * from performers order by id').fetchall()
    out = [dict(id=str(p['id']), name=p['name'], disambiguation=p['disambiguation'], gender=p['gender'], birthdate=date(p['birthdate'], p['birthdate_precision']), ethnicity=p['ethnicity'], country=p['country'], eye_color=p['eye_color'],
        height_cm=p['height'], measurements=p['measurements'], fake_tits=p['fake_tits'], penis_length=p['penis_length'], circumcised=p['circumcised'], career_start=date(p['career_start'], p['career_start_precision']),
        career_end=date(p['career_end'], p['career_end_precision']), tattoos=p['tattoos'], piercings=p['piercings'], favorite=bool(p['favorite']), image_path=image(base, 'performer', p['id'], p['image_blob']),
        rating100=p['rating'], details=p['details'], death_date=date(p['death_date'], p['death_date_precision']), hair_color=p['hair_color'], weight=p['weight'], ignore_auto_tag=bool(p['ignore_auto_tag']),
        created_at=p['created_at'], updated_at=p['updated_at'], tags=[dict(id=str(r[0])) for r in c.execute('select tag_id from performers_tags where performer_id=?', (p['id'],))], **kids(c, 'performer', p['id'])) for p in page(rows, v)]
    return dict(count=len(rows), performers=out)

def studios(c, base, v):
    rows = c.execute('select * from studios order by id').fetchall()
    out = [dict(id=str(s['id']), name=s['name'], parent_studio=dict(id=str(s['parent_id'])) if s['parent_id'] else None, details=s['details'], image_path=image(base, 'studio', s['id'], s['image_blob']), rating100=s['rating'],
        favorite=bool(s['favorite']), ignore_auto_tag=bool(s['ignore_auto_tag']), organized=bool(s['organized']), created_at=s['created_at'], updated_at=s['updated_at'], **kids(c, 'studio', s['id'])) for s in page(rows, v)]
    return dict(count=len(rows), studios=out)

def tags(c, base, v):
    rows = c.execute('select * from tags order by id').fetchall()
    out = [dict(id=str(t['id']), name=t['name'], sort_name=t['sort_name'], description=t['description'], favorite=bool(t['favorite']), image_path=image(base, 'tag', t['id'], t['image_blob']), ignore_auto_tag=bool(t['ignore_auto_tag']),
        created_at=t['created_at'], updated_at=t['updated_at'], parents=[dict(id=str(r[0])) for r in c.execute('select parent_id from tags_relations where child_id=?', (t['id'],))], **kids(c, 'tag', t['id'])) for t in page(rows, v)]
    return dict(count=len(rows), tags=out)

def filters(c):
    load = lambda t: json.loads(t) if t else None
    return [dict(id=str(f['id']), name=f['name'], mode=f['mode'], find_filter=load(f['find_filter']), object_filter=load(f['object_filter']), ui_options=load(f['ui_options'])) for f in c.execute('select * from saved_filters order by id')]

def backup(v, base):
    given = v.get('input') or {}
    if backup_kind == 'none': raise ValueError('could not back up the database')
    if 'includeBlobs' in given: raise ValueError('Packing all pictures takes a large Stash very long, so Alcova does not ask for it')
    if backup_kind == 'slow': time.sleep(60)
    version = db().execute('select max(version) from schema_migrations').fetchone()[0]
    name = f'{os.path.basename(database)}.{version}.20260101_000000'
    fd, path = tempfile.mkstemp(suffix='.sqlite'); os.close(fd)
    with sqlite3.connect(f'file:{database}?mode=ro', uri=True) as a, sqlite3.connect(path) as b: a.backup(b)
    h = secrets.token_hex(2)
    with lock: downloads[h] = path
    # Stash answers with its own address, which needn't be the one Alcova knows.
    return {'backupDatabase': f'http://stash.example:9999/downloads/{h}/{name}'}

ids = lambda c, sql, i: [dict(id=str(r[0])) for r in c.execute(sql, (i,))]
texts = lambda c, sql, i: [r[0] for r in c.execute(sql, (i,))]
def one(c, kind, i):
    """One item as Alcova reads it just before it sends a change, with Stash's names."""
    if kind == 'tag':
        t = c.execute('select * from tags where id=?', (i,)).fetchone()
        return t and dict(id=str(i), name=t['name'], description=t['description'], favorite=bool(t['favorite']), created_at=t['created_at'], aliases=texts(c, 'select alias from tag_aliases where tag_id=?', i),
            parents=ids(c, 'select parent_id from tags_relations where child_id=?', i))
    if kind == 'studio':
        t = c.execute('select * from studios where id=?', (i,)).fetchone()
        return t and dict(id=str(i), name=t['name'], details=t['details'], rating100=t['rating'], favorite=bool(t['favorite']), created_at=t['created_at'], aliases=texts(c, 'select alias from studio_aliases where studio_id=?', i),
            parent_studio=t['parent_id'] and dict(id=str(t['parent_id'])))
    if kind == 'performer':
        t = c.execute('select * from performers where id=?', (i,)).fetchone()
        return t and dict(id=str(i), name=t['name'], disambiguation=t['disambiguation'], details=t['details'], birthdate=date(t['birthdate'], t['birthdate_precision']), death_date=date(t['death_date'], t['death_date_precision']),
            country=t['country'], ethnicity=t['ethnicity'], eye_color=t['eye_color'], hair_color=t['hair_color'], height_cm=t['height'], weight=t['weight'], measurements=t['measurements'], tattoos=t['tattoos'], piercings=t['piercings'],
            rating100=t['rating'], favorite=bool(t['favorite']), created_at=t['created_at'], alias_list=texts(c, 'select alias from performer_aliases where performer_id=?', i),
            urls=texts(c, 'select url from performer_urls where performer_id=? order by position, url', i), tags=ids(c, 'select tag_id from performers_tags where performer_id=?', i))
    t = c.execute('select * from scenes where id=?', (i,)).fetchone()
    return t and dict(id=str(i), title=t['title'], code=t['code'], director=t['director'], details=t['details'], date=date(t['date'], t['date_precision']), organized=bool(t['organized']), rating100=t['rating'], created_at=t['created_at'],
        studio=t['studio_id'] and dict(id=str(t['studio_id'])), tags=ids(c, 'select tag_id from scenes_tags where scene_id=?', i), performers=ids(c, 'select performer_id from performers_scenes where scene_id=?', i),
        urls=texts(c, 'select url from scene_urls where scene_id=? order by position, url', i), play_history=texts(c, 'select view_date from scenes_view_dates where scene_id=? order by 1', i),
        o_history=texts(c, 'select o_date from scenes_o_dates where scene_id=? order by 1', i),
        scene_markers=[dict(id=str(m['id']), title=m['title'], seconds=m['seconds'], end_seconds=m['end_seconds'], created_at=m['created_at'], primary_tag=m['primary_tag_id'] and dict(id=str(m['primary_tag_id'])),
            tags=ids(c, 'select tag_id from scene_markers_tags where scene_marker_id=?', m['id'])) for m in c.execute('select * from scene_markers where scene_id=? order by id', (i,))])

def change(t, v):
    """The writes Alcova makes when it sends changes back, as Stash makes them."""
    c = sqlite3.connect(database, timeout=10)
    now = "strftime('%Y-%m-%dT%H:%M:%SZ','now')"
    def put(table, i, columns, given, key='id'):
        for field, column in columns:
            if field in given:
                x = given[field]
                if column.endswith('_id') and x is not None: x = int(x)  # Stash's ids come as text
                c.execute(f'update {table} set {column}=?, updated_at={now} where {key}=?', (x, i))
    def lists(table, column, owner, i, values, extra=''):
        c.execute(f'delete from {table} where {owner}=?', (i,))
        for n, x in enumerate(values): c.execute(f'insert into {table} values(?,{"?," if extra else ""}?)', (i, n, x) if extra else (i, x))
    def known(table, i):
        if c.execute(f'select 1 from {table} where id=?', (int(i),)).fetchone() is None: raise ValueError(f'{table[:-1]} with id {i} not found')
        return int(i)
    def when(at): return c.execute("select strftime('%Y-%m-%dT%H:%M:%SZ', ?)", (at,)).fetchone()[0]
    with c:
        if 'tagUpdate' in t:
            g = v['input']; i = known('tags', g['id'])
            if g.get('name') is not None and c.execute('select 1 from tags where lower(name)=lower(?) and id<>?', (g['name'], i)).fetchone(): raise ValueError(f"tag with name '{g['name']}' already exists")
            put('tags', i, [('name', 'name'), ('description', 'description'), ('favorite', 'favorite')], g)
            if 'aliases' in g: lists('tag_aliases', 'alias', 'tag_id', i, g['aliases'])
            if 'parent_ids' in g:
                c.execute('delete from tags_relations where child_id=?', (i,))
                for p in g['parent_ids']: c.execute('insert into tags_relations values(?,?)', (int(p), i))
            return {'tagUpdate': {'id': str(i)}}
        if 'studioUpdate' in t:
            g = v['input']; i = known('studios', g['id'])
            put('studios', i, [('name', 'name'), ('details', 'details'), ('rating100', 'rating'), ('favorite', 'favorite'), ('parent_id', 'parent_id')], g)
            if 'aliases' in g: lists('studio_aliases', 'alias', 'studio_id', i, g['aliases'])
            return {'studioUpdate': {'id': str(i)}}
        if 'performerUpdate' in t:
            g = v['input']; i = known('performers', g['id'])
            put('performers', i, [(f, f) for f in ('name', 'disambiguation', 'details', 'country', 'ethnicity', 'eye_color', 'hair_color', 'measurements', 'tattoos', 'piercings', 'favorite')] + [('height_cm', 'height'), ('weight', 'weight'), ('rating100', 'rating')], g)
            for f in ('birthdate', 'death_date'):
                if f in g: c.execute(f'update performers set {f}=?, {f}_precision=? where id=?', (g[f], None if g[f] is None else {4: 2, 7: 1}.get(len(g[f]), 0), i))
            if 'alias_list' in g: lists('performer_aliases', 'alias', 'performer_id', i, g['alias_list'])
            if 'urls' in g: c.execute('delete from performer_urls where performer_id=?', (i,)); [c.execute('insert into performer_urls values(?,?,?)', (i, n, u)) for n, u in enumerate(g['urls'])]
            if 'tag_ids' in g: lists('performers_tags', 'tag_id', 'performer_id', i, [int(x) for x in g['tag_ids']])
            return {'performerUpdate': {'id': str(i)}}
        if 'sceneUpdate' in t:
            g = v['input']; i = known('scenes', g['id'])
            if g.get('rating100') is not None and not 1 <= g['rating100'] <= 100: raise ValueError('rating100 must be between 1 and 100')
            put('scenes', i, [(f, f) for f in ('title', 'code', 'director', 'details', 'organized')] + [('rating100', 'rating'), ('studio_id', 'studio_id')], g)
            if 'date' in g: c.execute('update scenes set date=?, date_precision=? where id=?', (g['date'], None if g["date"] is None else {4: 2, 7: 1}.get(len(g["date"]), 0), i))
            if 'urls' in g: c.execute('delete from scene_urls where scene_id=?', (i,)); [c.execute('insert into scene_urls values(?,?,?)', (i, n, u)) for n, u in enumerate(g['urls'])]
            if 'tag_ids' in g: lists('scenes_tags', 'tag_id', 'scene_id', i, [int(x) for x in g['tag_ids']])
            if 'performer_ids' in g:
                c.execute('delete from performers_scenes where scene_id=?', (i,))
                for p in g['performer_ids']: c.execute('insert into performers_scenes values(?,?)', (int(p), i))
            return {'sceneUpdate': {'id': str(i)}}
        if 'sceneMarkerUpdate' in t:
            g = v['input']; i = known('scene_markers', g['id'])
            put('scene_markers', i, [('title', 'title'), ('seconds', 'seconds'), ('end_seconds', 'end_seconds'), ('primary_tag_id', 'primary_tag_id')], g)
            if 'tag_ids' in g: lists('scene_markers_tags', 'tag_id', 'scene_marker_id', i, [int(x) for x in g['tag_ids']])
            return {'sceneMarkerUpdate': {'id': str(i)}}
        for name, table in (('sceneAddPlay', 'scenes_view_dates'), ('sceneAddO', 'scenes_o_dates')):
            if name in t:
                i = known('scenes', v['id'])
                for at in v.get('times') or []: c.execute(f'insert into {table} values(?,?)', (i, when(at)))
                return {name: {'count': c.execute(f'select count(*) from {table} where scene_id=?', (i,)).fetchone()[0]}}
    raise ValueError('a change this made-up Stash does not know')

def answer(q, base):
    t, v = q['query'], q.get('variables') or {}
    if 'AlcovaBackup' in t: return backup(v, base)
    c = db()
    count = lambda table: c.execute(f'select count(*) from {table}').fetchone()[0]
    if 'AlcovaHello' in t: return {'version': {'version': 'v0.0.0-made-up'}}
    if 'AlcovaLook' in t:
        roots = [r[0] for r in c.execute('select path from folders where parent_folder_id is null and zip_file_id is null order by path')]
        return {'stats': dict(scene_count=count('scenes'), performer_count=count('performers'), studio_count=count('studios'), tag_count=count('tags'), image_count=0, gallery_count=0, group_count=count('groups')),
                'findSavedFilters': [dict(name=f['name'], mode=f['mode']) for f in filters(c)], 'configuration': {'general': {'excludes': EXCLUDES, 'stashes': [dict(path=r, excludeVideo=False) for r in roots]}}}
    if 'AlcovaServices' in t: return {'configuration': {'general': {'stashBoxes': control.get('boxes', BOXES)}}}
    if 'AlcovaSkips' in t: return {'configuration': {'general': {'excludes': EXCLUDES}}}
    if 'AlcovaMade' in t: return {'configuration': {'general': {'generatedPath': '/generated'}}, 'findScenes': scenes(c, base, {'page': 1, 'per': 24})}
    if 'AlcovaPictures' in t: return {'configuration': {'general': dict(blobsStorage='FILESYSTEM' if blobs else 'DATABASE', blobsPath='/blobs')}}
    if 'AlcovaFaces' in t:
        kind, some = next((k, f) for k, f in (('performers', performers), ('studios', studios), ('tags', tags)) if 'find' + k.title() in t)
        return {'find' + kind.title(): some(c, base, {'per': -1})}
    if 'AlcovaScenes' in t: return {'findScenes': scenes(c, base, v)}
    if 'AlcovaSome' in t: return {'findScenes': scenes(c, base, {'page': 1, 'per': 200})}
    if 'AlcovaPerformers' in t: return {'findPerformers': performers(c, base, v)}
    if 'AlcovaStudios' in t: return {'findStudios': studios(c, base, v)}
    if 'AlcovaTags' in t: return {'findTags': tags(c, base, v)}
    if 'AlcovaPluginTags' in t: return {'findTags': tags(c, base, {'per': -1})}
    if 'AlcovaFilters' in t or 'AlcovaSaved' in t: return {'findSavedFilters': filters(c)}
    for kind in ('tag', 'studio', 'performer', 'scene'):
        if f'AlcovaOne{kind.title()}' in t: return {'find' + kind.title(): one(c, kind, int(v['id']))}
    raise ValueError('a question this made-up Stash does not know')

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, status, body, kind):
        self.send_response(status); self.send_header('content-type', kind); self.send_header('content-length', str(len(body))); self.end_headers(); self.wfile.write(body)
    def allowed(self): return not key or self.headers.get('ApiKey') == key
    def write(self, q):
        with lock:
            fault = control['fault']
            if fault in ('timeout_after', 'timeout_before', 'refuse'): control['fault'] = None
            if fault == 'fail_after':
                if control['n'] <= 0: control['failing'] = True
                else: control['n'] -= 1
            failing = control['failing']
        if failing: return self.send(500, b'', 'text/plain')
        if fault == 'refuse': return self.send(200, json.dumps({'errors': [{'message': 'refused by the made-up Stash'}], 'data': None}).encode(), 'application/json')
        if fault == 'timeout_before': time.sleep(LATE); return self.send(504, b'', 'text/plain')
        try:
            a = {'data': change(q['query'], q.get('variables') or {})}
            with lock: control['writes'] += 1
        except Exception as e: a = {'errors': [{'message': str(e)}], 'data': None}
        if fault == 'timeout_after': time.sleep(LATE)
        try: self.send(200, json.dumps(a).encode(), 'application/json')
        except (BrokenPipeError, ConnectionResetError): pass
    def do_GET(self):
        if self.path == '/_control': return self.send(200, json.dumps({'writes': control['writes']}).encode(), 'application/json')
        if not self.allowed(): return self.send(401, b'', 'text/plain')
        parts = self.path.split('?')[0].strip('/').split('/')
        if len(parts) == 3 and parts[0] == 'downloads':
            with lock: path = downloads.pop(parts[1], None)
            if not path: return self.send(404, b'', 'text/plain')
            self.send_response(200); self.send_header('content-type', 'application/octet-stream'); self.send_header('content-length', str(os.path.getsize(path))); self.end_headers()
            with open(path, 'rb') as f:
                while chunk := f.read(1 << 16): self.wfile.write(chunk)
            os.remove(path)
            return
        if len(parts) != 3 or parts[0] not in ('scene', 'performer', 'studio', 'tag'): return self.send(200, b'here', 'text/plain')
        column = 'cover_blob' if parts[0] == 'scene' else 'image_blob'
        row = db().execute(f'select {column} from {parts[0]}s where id=?', (int(parts[1]),)).fetchone()
        sum = row[0] if row else None
        found = db().execute('select blob from blobs where checksum=?', (sum,)).fetchone() if sum else None
        data = found[0] if found and found[0] else open(os.path.join(blobs, sum[:2], sum[2:4], sum), 'rb').read() if sum and blobs and os.path.exists(os.path.join(blobs, sum[:2], sum[2:4], sum)) else None
        # Like Stash, something without a picture of its own gets a made-up one.
        self.send(200, data, 'image/jpeg') if data else self.send(200, SVG, 'image/svg+xml')
    def do_POST(self):
        global key
        q = json.loads(self.rfile.read(int(self.headers['content-length'])))
        if self.path == '/_control':
            with lock:
                if q.get('clear'): control.update(fault=None, n=0, failing=False)
                if 'boxes' in q: control['boxes'] = q['boxes']
                if 'fault' in q: control.update(fault=q['fault'], n=q.get('n', 0))
                if 'key' in q: key = q['key']
            return self.send(200, b'{}', 'application/json')
        if q.get('query', '').lstrip().startswith('mutation') and 'AlcovaBackup' not in q['query'] and self.allowed(): return self.write(q)
        if not self.allowed(): a = {'errors': [{'message': 'not authorized'}], 'data': None}
        else:
            try: a = {'data': answer(q, 'http://' + self.headers['host'])}
            except Exception as e: a = {'errors': [{'message': str(e)}], 'data': None}
        self.send(200, json.dumps(a).encode(), 'application/json')

s = ThreadingHTTPServer(('127.0.0.1', port), H)
print(s.server_address[1], flush=True)
s.serve_forever()
