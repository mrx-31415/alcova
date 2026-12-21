"""How Alcova could send changes back to a connected Stash safely: a prototype for H7 (#23), not the build.

What is sent is what changed here since both sides last agreed (`stash_agreed`, from the sync in #87): a field whose
value here differs from the agreed one, on an item still linked to Stash, with no choice waiting. Plays are events:
a play here that Stash doesn't have is added, never anything taken away.

Stash has no conditional writes and no idempotency keys, so the safety is on Alcova's side:
- Just before each write the item is read from Stash. Only when Stash still has the agreed value is it written. If Stash
  has the new value already, the two agree and nothing is written; anything else means Stash changed it too, and it
  becomes a choice. A deleted item is gone, and an id that now names a different item (another creation time) is never
  written.
- Each write is journaled before it is made, with a key of its own, the value before and the value after. Afterwards
  Stash is read again: only a read-back with the new value counts as sent, and only then does the agreed value move.
- A write whose answer is lost is unsure. Retrying reads Stash first: the new value there means it landed, the old one
  means it can be made again, anything else is a choice. Plays are checked by their time, so none is added twice.
- A refused key stops the whole batch with nothing marked sent. A refusal of one value is kept with Stash's reason,
  and the batch goes on. A lost answer or a server error stops the batch: what was sent stays sent, the rest waits.

`python3 send.py ALCOVA_DB STASH_URL KEY STASH_NAME OWNER` prints a dry run and changes nothing."""
import json, sqlite3, sys, time, urllib.error, urllib.request, uuid
from datetime import datetime, timezone

# What is sent, kind by kind: Alcova's column, Stash's name for the field when read and when written.
FIELDS = {('tag', 'name'): ('tags', 'name', 'name', 'name'), ('performer', 'name'): ('performers', 'name', 'name', 'name'),
          ('scene', 'title'): ('scenes', 'title', 'title', 'title')}
READ = {'tag': ('findTag', 'id name created_at'), 'performer': ('findPerformer', 'id name created_at'),
        'scene': ('findScene', 'id title rating100 created_at play_history')}
WRITE = {'tag': ('tagUpdate', 'TagUpdateInput'), 'performer': ('performerUpdate', 'PerformerUpdateInput'), 'scene': ('sceneUpdate', 'SceneUpdateInput')}

class KeyLost(Exception): """Stash refused the key: nothing more is tried until there is a working one."""
class Unsure(Exception): """No answer, or a server error: the write may or may not have been made."""
class Refused(Exception): """Stash answered with an error: it didn't make the change."""

class Stash:
    def __init__(self, url, key, wait=1.0): self.url, self.key, self.wait = url.rstrip('/') + '/graphql', key, wait
    def ask(self, query, variables, writing=False):
        r = urllib.request.Request(self.url, json.dumps({'query': query, 'variables': variables}).encode(), {'content-type': 'application/json', 'ApiKey': self.key})
        try:
            with urllib.request.urlopen(r, timeout=self.wait) as a: body = json.loads(a.read())
        except urllib.error.HTTPError as e:
            if e.code in (401, 403): raise KeyLost(f'Stash refused the key ({e.code})')
            if writing: raise Unsure(f'Stash answered {e.code}')
            raise
        except (TimeoutError, OSError) as e:
            if writing: raise Unsure(f'no answer: {e}')
            raise
        if body.get('errors'):
            m = '; '.join(x['message'] for x in body['errors'])
            if 'not authorized' in m.lower(): raise KeyLost(m)
            raise Refused(m)
        return body['data']
    def item(self, kind, stash_id):
        name, fields = READ[kind]
        return self.ask(f'query Send($id: ID!) {{ {name}(id: $id) {{ {fields} }} }}', {'id': stash_id})[name]

def seconds(s): return int(datetime.fromisoformat(s.replace('Z', '+00:00')).timestamp())
def stamp(t): return datetime.fromtimestamp(t, timezone.utc).strftime('%Y-%m-%dT%H:%M:%SZ')
def plain(v): return None if v == '' else v  # Stash keeps no title as '', Alcova as nothing

class Change:
    def __init__(self, kind, item, stash_id, field, before, after, born=None):
        self.kind, self.item, self.stash_id, self.field, self.before, self.after, self.born = kind, item, stash_id, field, before, after, born
    def __repr__(self): return f'{self.kind} {self.stash_id} {self.field}: {self.before!r} -> {self.after!r}'
    def theirs(self, found):
        """The field as Stash has it now, in Alcova's terms."""
        if self.field == 'play': return self.after if any(seconds(p) == self.after for p in found['play_history']) else None
        if self.field.startswith('rating@'): return found['rating100']
        return plain(found[FIELDS[(self.kind, self.field)][2]])

def ours(alc, kind, item, field):
    if field.startswith('rating@'):
        r = alc.execute('select rating from ratings where person_id=? and kind=? and item=?', (int(field[7:]), kind, item)).fetchone()
        return r and r[0]
    table, column, _, _ = FIELDS[(kind, field)]
    r = alc.execute(f'select {column} from {table} where id=?', (item,)).fetchone()
    return r and plain(r[0])

def plan(alc, stash, owner, since=0, born=None):
    """What would go to Stash: fields changed only here, and plays here newer than `since` on linked scenes. `born`
    gives the creation time Stash had for each linked item when it was linked, as the build would keep in stash_links."""
    born = born or {}
    out = []
    rows = alc.execute("""select l.kind,l.item,l.stash_id,a.field,a.value from stash_links l join stash_agreed a on a.stash=l.stash and a.kind=l.kind and a.item=l.item
        where l.stash=? and l.gone_at is null and not exists (select 1 from stash_choices c where c.stash=a.stash and c.kind=a.kind and c.item=a.item and c.field=a.field)
        order by l.kind,l.item,a.field""", (stash,)).fetchall()
    for kind, item, stash_id, field, value in rows:
        if (kind, field) not in FIELDS and field != f'rating@{owner}' or (field.startswith('rating@') and kind != 'scene'): continue
        before, now = plain(json.loads(value)), ours(alc, kind, item, field)
        if now != before: out.append(Change(kind, item, stash_id, field, before, now, born.get((kind, stash_id))))
    plays = alc.execute("""select l.item,l.stash_id,h.at from history h join stash_links l on l.kind='scene' and l.item=h.scene_id and l.stash=? and l.gone_at is null
        where h.person_id=? and h.what='play' and h.at>? order by h.at""", (stash, owner, since)).fetchall()
    out += [Change('scene', item, stash_id, 'play', None, at, born.get(('scene', stash_id))) for item, stash_id, at in plays]
    return out

def look(stash, c):
    """What sending `c` would do now: send, already (Stash has it), changed (Stash changed it too), gone, or reused."""
    found = stash.item(c.kind, c.stash_id)
    if found is None: return 'gone', None
    if c.born and found['created_at'] != c.born: return 'reused', None
    theirs = c.theirs(found)
    if theirs == c.after: return 'already', theirs
    if c.field == 'play' or theirs == c.before: return 'send', theirs
    return 'changed', theirs

def dry_run(stash, changes): return [(c, *look(stash, c)) for c in changes]

JOURNAL = """create table if not exists sends (key text primary key, kind text, item integer, stash_id text, field text, before text, after text, born text,
    state text, attempts integer default 0, note text, at integer)"""

def journal(path):
    j = sqlite3.connect(path); j.execute(JOURNAL); return j

def write(stash, c):
    if c.field == 'play':
        return stash.ask('mutation Send($id: ID!, $times: [Timestamp!]) { sceneAddPlay(id: $id, times: $times) { count } }', {'id': c.stash_id, 'times': [stamp(c.after)]}, writing=True)
    name, kind = WRITE[c.kind]
    field = 'rating100' if c.field.startswith('rating@') else FIELDS[(c.kind, c.field)][3]
    return stash.ask(f'mutation Send($input: {kind}!) {{ {name}(input: $input) {{ id }} }}', {'input': {'id': c.stash_id, field: c.after}}, writing=True)

def agree(alc, stash_name, c):
    """Both sides have the new value now. Plays have no agreed value: Stash having it is enough."""
    if c.field == 'play' or alc is None: return
    with alc: alc.execute('update stash_agreed set value=? where stash=? and kind=? and item=? and field=?', (json.dumps(c.after), stash_name, c.kind, c.item, c.field))

def one(alc, stash, stash_name, j, key, c):
    """Checks, writes and reads back one change, keeping the journal row `key` up to date. Stops the batch by raising."""
    mark = lambda state, note=None: (j.execute('update sends set state=?, note=?, at=? where key=?', (state, note, int(time.time()), key)), j.commit())
    try: verdict, theirs = look(stash, c)
    except KeyLost as e: mark('waiting', str(e)); raise
    except (OSError, urllib.error.HTTPError) as e: mark('waiting', f'Stash could not be read: {e}'); raise Unsure(str(e))
    if verdict == 'already': agree(alc, stash_name, c); return mark('sent', 'Stash had it already')
    if verdict != 'send': return mark(verdict, None if theirs is None else f'Stash has {theirs!r}')
    j.execute('update sends set attempts=attempts+1 where key=?', (key,)); j.commit()
    try: write(stash, c)
    except KeyLost as e: mark('waiting', str(e)); raise
    except Refused as e: return mark('refused', str(e))
    except Unsure as e: mark('unsure', str(e)); raise
    verdict, theirs = look(stash, c)
    if verdict == 'already': agree(alc, stash_name, c); return mark('sent')
    mark('unsure', f'read back {theirs!r}')
    raise Unsure('the read-back differs')

def send(alc, stash, stash_name, j, changes):
    """Sends a batch in order. Returns how far it got; a lost key or an unsure write stops it."""
    done = 0
    for c in changes:
        key = uuid.uuid4().hex
        j.execute('insert into sends(key,kind,item,stash_id,field,before,after,born,state,at) values(?,?,?,?,?,?,?,?,?,?)',
                  (key, c.kind, c.item, c.stash_id, c.field, json.dumps(c.before), json.dumps(c.after), c.born, 'sending', int(time.time())))
        j.commit()
        try: one(alc, stash, stash_name, j, key, c)
        except (KeyLost, Unsure): return done
        done += 1
    return done

def retry(alc, stash, stash_name, j):
    """Picks up what is unsure, waiting for a key, or was being sent when Alcova stopped, under its own key."""
    rows = j.execute("select key,kind,item,stash_id,field,before,after,born from sends where state in ('sending','unsure','waiting') order by rowid").fetchall()
    for key, kind, item, stash_id, field, before, after, born in rows:
        c = Change(kind, item, stash_id, field, json.loads(before), json.loads(after), born)
        try: one(alc, stash, stash_name, j, key, c)
        except (KeyLost, Unsure): return False
    return True

def report(results):
    words = {'send': 'would be sent', 'already': 'Stash has it already: nothing to send', 'changed': 'changed in Stash too: needs a choice, nothing sent',
             'gone': 'gone from Stash: nothing sent', 'reused': 'the id now names something else in Stash: never sent'}
    lines = ['| What | Stash has now | Alcova has | Then |', '|---|---|---|---|']
    for c, verdict, theirs in results:
        what = f'{c.kind} {c.stash_id}: ' + ('a play at ' + stamp(c.after) if c.field == 'play' else c.field.split('@')[0])
        lines.append(f"| {what} | {'' if c.field == 'play' else json.dumps(theirs)} | {'' if c.field == 'play' else json.dumps(c.after)} | {words[verdict]} |")
    return '\n'.join(lines)

if __name__ == '__main__':
    path, url, key, name, owner = sys.argv[1:6]
    alc = sqlite3.connect(f'file:{path}?mode=ro', uri=True)
    print(report(dry_run(Stash(url, key), plan(alc, name, int(owner)))))
