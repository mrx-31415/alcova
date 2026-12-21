"""A made-up Stash that can be written to, for trying how Alcova would send changes back (H7, #23).
python3 stash_writable.py PORT STASH_DATABASE KEY — port 0 picks a free one, which is printed.

It answers the few reads and writes the prototype in send.py makes, with Stash's own names for them, on a database
in Stash's shape (`server/fixtures/stash.sql`). Like Stash it has no conditional writes and no idempotency keys.
`POST /_control` sets what goes wrong next, so each failure can be tried offline:
  {"fault": "timeout_after"}   the next write is made, but the answer comes too late
  {"fault": "timeout_before"}  the next write answers too late and isn't made
  {"fault": "refuse"}          the next write is refused with an error, as Stash does for a bad value
  {"fault": "fail_after", "n": 1}  after n more writes, every write fails with 500 until cleared
  {"key": "other"}             the key changes, as when someone makes a new one in Stash
  {"clear": true}              no more faults
`GET /_control` tells how many writes were made, to show nothing was sent twice. Every name is invented."""
import json, sqlite3, sys, threading, time
from datetime import datetime, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

port, database, key = int(sys.argv[1]), sys.argv[2], sys.argv[3] if len(sys.argv) > 3 else ''
state = {'fault': None, 'n': 0, 'writes': 0, 'failing': False}
lock = threading.Lock()
LATE = 3.0  # longer than the prototype waits

def db():
    c = sqlite3.connect(database, timeout=5)
    c.row_factory = sqlite3.Row
    return c

def stamp(s): return datetime.fromisoformat(s.replace('Z', '+00:00')).astimezone(timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')

def read(t, v):
    c, i = db(), int(v['id'])
    if 'findTag' in t:
        r = c.execute('select id,name,created_at from tags where id=?', (i,)).fetchone()
        return {'findTag': r and dict(id=str(r['id']), name=r['name'], created_at=r['created_at'])}
    if 'findPerformer' in t:
        r = c.execute('select id,name,created_at from performers where id=?', (i,)).fetchone()
        return {'findPerformer': r and dict(id=str(r['id']), name=r['name'], created_at=r['created_at'])}
    if 'findScene' in t:
        r = c.execute('select id,title,rating,created_at from scenes where id=?', (i,)).fetchone()
        plays = [x[0] for x in c.execute('select view_date from scenes_view_dates where scene_id=? order by view_date', (i,))]
        return {'findScene': r and dict(id=str(r['id']), title=r['title'], rating100=r['rating'], created_at=r['created_at'], play_history=plays)}
    raise ValueError('a question this made-up Stash does not know')

def write(t, v):
    c = db()
    with c:
        if 'tagUpdate' in t:
            i, name = int(v['input']['id']), v['input'].get('name')
            if c.execute('select 1 from tags where id=?', (i,)).fetchone() is None: raise ValueError(f'tag with id {i} not found')
            if name is not None and c.execute('select 1 from tags where lower(name)=lower(?) and id<>?', (name, i)).fetchone(): raise ValueError(f"tag with name '{name}' already exists")
            c.execute("update tags set name=?, updated_at=strftime('%Y-%m-%dT%H:%M:%SZ','now') where id=?", (name, i))
            return {'tagUpdate': {'id': str(i), 'name': name}}
        if 'performerUpdate' in t:
            i = int(v['input']['id'])
            if c.execute('select 1 from performers where id=?', (i,)).fetchone() is None: raise ValueError(f'performer with id {i} not found')
            c.execute("update performers set name=?, updated_at=strftime('%Y-%m-%dT%H:%M:%SZ','now') where id=?", (v['input']['name'], i))
            return {'performerUpdate': {'id': str(i)}}
        if 'sceneUpdate' in t:
            given, i = v['input'], int(v['input']['id'])
            if c.execute('select 1 from scenes where id=?', (i,)).fetchone() is None: raise ValueError(f'scene with id {i} not found')
            if 'rating100' in given and given['rating100'] is not None and not 1 <= given['rating100'] <= 100: raise ValueError('rating100 must be between 1 and 100')
            for field, column in (('title', 'title'), ('rating100', 'rating')):
                if field in given: c.execute(f"update scenes set {column}=?, updated_at=strftime('%Y-%m-%dT%H:%M:%SZ','now') where id=?", (given[field], i))
            return {'sceneUpdate': {'id': str(i)}}
        if 'sceneAddPlay' in t:
            i = int(v['id'])
            for at in v.get('times') or []: c.execute('insert into scenes_view_dates values(?,?)', (i, stamp(at)))
            return {'sceneAddPlay': {'count': c.execute('select count(*) from scenes_view_dates where scene_id=?', (i,)).fetchone()[0]}}
    raise ValueError('a change this made-up Stash does not know')

class H(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def send(self, status, body):
        b = json.dumps(body).encode() if body is not None else b''
        try:
            self.send_response(status); self.send_header('content-type', 'application/json'); self.send_header('content-length', str(len(b))); self.end_headers(); self.wfile.write(b)
        except (BrokenPipeError, ConnectionResetError): pass  # the asker stopped waiting
    def do_GET(self):
        if self.path == '/_control': return self.send(200, {'writes': state['writes']})
        self.send(200, None)
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['content-length'])) or b'{}')
        global key
        if self.path == '/_control':
            with lock:
                if body.get('clear'): state.update(fault=None, n=0, failing=False)
                if 'fault' in body: state.update(fault=body['fault'], n=body.get('n', 0))
                if 'key' in body: key = body['key']
            return self.send(200, {'ok': True})
        if key and self.headers.get('ApiKey') != key: return self.send(401, None)  # as Stash answers a wrong key
        t, v = body['query'], body.get('variables') or {}
        if not t.lstrip().startswith('mutation'):
            try: return self.send(200, {'data': read(t, v)})
            except Exception as e: return self.send(200, {'errors': [{'message': str(e)}], 'data': None})
        with lock:
            fault = state['fault']
            if fault in ('timeout_after', 'timeout_before', 'refuse'): state['fault'] = None
            if fault == 'fail_after':
                if state['n'] <= 0: state['failing'] = True
                else: state['n'] -= 1
            failing = state['failing']
        if failing: return self.send(500, None)
        if fault == 'refuse': return self.send(200, {'errors': [{'message': 'refused by the made-up Stash'}], 'data': None})
        if fault == 'timeout_before': time.sleep(LATE); return self.send(504, None)
        try:
            data = write(t, v)
            with lock: state['writes'] += 1
        except Exception as e: return self.send(200, {'errors': [{'message': str(e)}], 'data': None})
        if fault == 'timeout_after': time.sleep(LATE)
        self.send(200, {'data': data})

s = ThreadingHTTPServer(('127.0.0.1', port), H)
print(s.server_address[1], flush=True)
s.serve_forever()
