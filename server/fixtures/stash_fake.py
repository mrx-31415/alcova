"""A made-up Stash for tests: python3 stash_fake.py PORT STASH_DATABASE [BLOBS_FOLDER] [KEY] [BACKUP]
It answers the questions Alcova asks Stash's web API from a Stash database file, such as the one library.py makes,
so a copy through the API can be compared with the move from the file. Port 0 picks a free one; the port is printed.
Without a key it asks for none. BACKUP is how it backs up its database for download: `zip` with the blobs folder, as
Stash does since 0.31 (the default), `sqlite` for the database alone, as an older Stash, or `none`. A download can be
fetched once, as from Stash. Every name in its databases is invented."""
import json, os, secrets, sqlite3, sys, tempfile, threading, zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

port, database = int(sys.argv[1]), sys.argv[2]
blobs = sys.argv[3] if len(sys.argv) > 3 and sys.argv[3] else None
key = sys.argv[4] if len(sys.argv) > 4 else ''
backup_kind = sys.argv[5] if len(sys.argv) > 5 else 'zip'
downloads, lock = {}, threading.Lock()
SVG = b'<svg xmlns="http://www.w3.org/2000/svg"/>'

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
    if 'includeBlobs' in given and backup_kind == 'sqlite': raise ValueError('Field "includeBlobs" is not defined by type "BackupDatabaseInput".')
    version = db().execute('select max(version) from schema_migrations').fetchone()[0]
    name = f'{os.path.basename(database)}.{version}.20260101_000000'
    fd, path = tempfile.mkstemp(suffix='.sqlite'); os.close(fd)
    with sqlite3.connect(f'file:{database}?mode=ro', uri=True) as a, sqlite3.connect(path) as b: a.backup(b)
    if given.get('includeBlobs') and blobs:
        fd, out = tempfile.mkstemp(suffix='.zip'); os.close(fd)
        with zipfile.ZipFile(out, 'w', zipfile.ZIP_DEFLATED) as z:
            z.write(path, os.path.basename(database))
            for d, _, files in os.walk(blobs):
                for f in files: z.write(os.path.join(d, f), 'blobs/' + os.path.relpath(os.path.join(d, f), blobs).replace(os.sep, '/'))
        os.remove(path); path, name = out, name + '.zip'
    h = secrets.token_hex(2)
    with lock: downloads[h] = path
    # Stash answers with its own address, which needn't be the one Alcova knows.
    return {'backupDatabase': f'http://stash.example:9999/downloads/{h}/{name}'}

def answer(q, base):
    t, v = q['query'], q.get('variables') or {}
    if 'AlcovaBackup' in t: return backup(v, base)
    c = db()
    count = lambda table: c.execute(f'select count(*) from {table}').fetchone()[0]
    if 'AlcovaHello' in t: return {'version': {'version': 'v0.0.0-made-up'}}
    if 'AlcovaLook' in t:
        roots = [r[0] for r in c.execute('select path from folders where parent_folder_id is null and zip_file_id is null order by path')]
        return {'stats': dict(scene_count=count('scenes'), performer_count=count('performers'), studio_count=count('studios'), tag_count=count('tags'), image_count=0, gallery_count=0, group_count=count('groups')),
                'findSavedFilters': [dict(name=f['name'], mode=f['mode']) for f in filters(c)], 'configuration': {'general': {'stashes': [dict(path=r, excludeVideo=False) for r in roots]}}}
    if 'AlcovaScenes' in t: return {'findScenes': scenes(c, base, v)}
    if 'AlcovaSome' in t: return {'findScenes': scenes(c, base, {'page': 1, 'per': 200})}
    if 'AlcovaPerformers' in t: return {'findPerformers': performers(c, base, v)}
    if 'AlcovaStudios' in t: return {'findStudios': studios(c, base, v)}
    if 'AlcovaTags' in t: return {'findTags': tags(c, base, v)}
    if 'AlcovaPluginTags' in t: return {'findTags': tags(c, base, {'per': -1})}
    if 'AlcovaFilters' in t or 'AlcovaSaved' in t: return {'findSavedFilters': filters(c)}
    raise ValueError('a question this made-up Stash does not know')

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, status, body, kind):
        self.send_response(status); self.send_header('content-type', kind); self.send_header('content-length', str(len(body))); self.end_headers(); self.wfile.write(body)
    def allowed(self): return not key or self.headers.get('ApiKey') == key
    def do_GET(self):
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
        q = json.loads(self.rfile.read(int(self.headers['content-length'])))
        if not self.allowed(): a = {'errors': [{'message': 'not authorized'}], 'data': None}
        else:
            try: a = {'data': answer(q, 'http://' + self.headers['host'])}
            except Exception as e: a = {'errors': [{'message': str(e)}], 'data': None}
        self.send(200, json.dumps(a).encode(), 'application/json')

s = ThreadingHTTPServer(('127.0.0.1', port), H)
print(s.server_address[1], flush=True)
s.serve_forever()
