"""Each way sending back can go wrong, offline against the writable made-up Stash: python3 -m unittest test_send.py
Alcova's side is a small database with the same tables and columns the prototype reads in Alcova's own."""
import hashlib, json, os, sqlite3, subprocess, sys, tempfile, unittest, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import send

HERE = os.path.dirname(os.path.abspath(__file__))
SCHEMA = os.path.join(HERE, '../../server/fixtures/stash.sql')
KEY, NAME, OWNER = 'made-up-key', 'made-up', 1
BORN = '2024-01-01T00:00:00Z'

def made_up_stash(path):
    c = sqlite3.connect(path)
    c.executescript(open(SCHEMA).read())
    c.executescript(f"""INSERT INTO tags(id,name,created_at,updated_at) VALUES(1,'Beach','{BORN}','{BORN}'),(2,'Forest','{BORN}','{BORN}'),(3,'Lake','{BORN}','{BORN}');
        INSERT INTO performers(id,name,created_at,updated_at) VALUES(1,'Ada Birch','{BORN}','{BORN}');
        INSERT INTO scenes(id,title,organized,created_at,updated_at) VALUES(1,'Golden Morning',0,'{BORN}','{BORN}'),(2,'Windy Morning',0,'{BORN}','{BORN}');
        INSERT INTO scenes_view_dates VALUES(1,'2025-01-01T10:00:00Z');""")
    c.commit(); c.close()

def made_up_alcova(path):
    """As after a copy and a sync: everything linked, every field agreed."""
    c = sqlite3.connect(path)
    c.executescript("""CREATE TABLE tags(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE performers(id INTEGER PRIMARY KEY, name TEXT); CREATE TABLE scenes(id INTEGER PRIMARY KEY, title TEXT);
        CREATE TABLE ratings(person_id INTEGER, kind TEXT, item INTEGER, rating INTEGER, PRIMARY KEY(person_id,kind,item));
        CREATE TABLE history(id INTEGER PRIMARY KEY, person_id INTEGER, scene_id INTEGER, what TEXT, at INTEGER);
        CREATE TABLE stash_links(stash TEXT, kind TEXT, stash_id TEXT, item INTEGER, run_id INTEGER, made INTEGER, gone_at INTEGER, PRIMARY KEY(stash,kind,stash_id));
        CREATE TABLE stash_agreed(stash TEXT, kind TEXT, item INTEGER, field TEXT, value TEXT, PRIMARY KEY(stash,kind,item,field));
        CREATE TABLE stash_choices(stash TEXT, kind TEXT, item INTEGER, field TEXT, ours TEXT, theirs TEXT, at INTEGER, PRIMARY KEY(stash,kind,item,field));
        INSERT INTO tags VALUES(11,'Beach'),(12,'Forest'),(13,'Lake'); INSERT INTO performers VALUES(21,'Ada Birch'); INSERT INTO scenes VALUES(31,'Golden Morning'),(32,'Windy Morning');
        INSERT INTO history(person_id,scene_id,what,at) VALUES(1,31,'play',1735725600);""")
    for kind, item, sid, field, value in [('tag', 11, '1', 'name', 'Beach'), ('tag', 12, '2', 'name', 'Forest'), ('tag', 13, '3', 'name', 'Lake'), ('performer', 21, '1', 'name', 'Ada Birch'),
                                          ('scene', 31, '1', 'title', 'Golden Morning'), ('scene', 32, '2', 'title', 'Windy Morning'), ('scene', 31, '1', f'rating@{OWNER}', None), ('scene', 32, '2', f'rating@{OWNER}', None),
                                          ('scene', 31, '1', 'rating@2', None)]:
        c.execute('INSERT OR IGNORE INTO stash_links VALUES(?,?,?,?,1,1,NULL)', (NAME, kind, sid, item))
        c.execute('INSERT INTO stash_agreed VALUES(?,?,?,?,?)', (NAME, kind, item, field, json.dumps(value)))
    c.commit()
    return c

class Sending(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.db = os.path.join(self.dir.name, 'stash.sqlite')
        made_up_stash(self.db)
        self.fake = subprocess.Popen([sys.executable, os.path.join(HERE, 'stash_writable.py'), '0', self.db, KEY], stdout=subprocess.PIPE, text=True)
        self.url = f'http://127.0.0.1:{self.fake.stdout.readline().strip()}'
        self.stash = send.Stash(self.url, KEY, wait=1.0)
        self.alc = made_up_alcova(os.path.join(self.dir.name, 'alcova.db'))
        self.j = send.journal(os.path.join(self.dir.name, 'journal.db'))
        self.born = {(k, str(i)): BORN for k in ('tag', 'performer', 'scene') for i in range(1, 4)}
    def tearDown(self):
        self.fake.kill(); self.fake.wait(); self.fake.stdout.close(); self.alc.close(); self.j.close(); self.dir.cleanup()

    def control(self, **body):
        urllib.request.urlopen(urllib.request.Request(self.url + '/_control', json.dumps(body).encode(), {'content-type': 'application/json'})).read()
    def writes(self): return json.loads(urllib.request.urlopen(self.url + '/_control').read())['writes']
    def stash_sql(self, q, *a):
        c = sqlite3.connect(self.db)
        with c: r = c.execute(q, a).fetchall()
        c.close(); return r
    def here(self, q, *a):
        with self.alc: return self.alc.execute(q, a).fetchall()
    def plan(self): return send.plan(self.alc, NAME, OWNER, since=1735725600, born=self.born)
    def states(self): return [r[0] for r in self.j.execute('select state from sends order by rowid')]
    def agreed(self, kind, item, field): return json.loads(self.here('select value from stash_agreed where kind=? and item=? and field=?', kind, item, field)[0][0])
    def hash(self): return hashlib.sha256(open(self.db, 'rb').read()).hexdigest()

    def test_nothing_changed_here_plans_nothing(self):
        self.assertEqual(self.plan(), [])

    def test_a_dry_run_for_a_tag_rename_shows_the_change_and_writes_nothing(self):
        self.here("update tags set name='Beach day' where id=11")
        before = self.hash()
        r = send.dry_run(self.stash, self.plan())
        self.assertEqual([(c.kind, c.stash_id, c.before, c.after, v) for c, v, _ in r], [('tag', '1', 'Beach', 'Beach day', 'send')])
        self.assertIn('| tag 1: name | "Beach" | "Beach day" | would be sent |', send.report(r))
        self.assertEqual((self.hash(), self.writes()), (before, 0))

    def test_a_rename_is_sent_read_back_and_agreed_once(self):
        self.here("update tags set name='Beach day' where id=11")
        self.assertEqual(send.send(self.alc, self.stash, NAME, self.j, self.plan()), 1)
        self.assertEqual(self.stash_sql('select name from tags where id=1'), [('Beach day',)])
        self.assertEqual((self.states(), self.agreed('tag', 11, 'name'), self.writes()), (['sent'], 'Beach day', 1))
        self.assertEqual(self.plan(), [])

    def test_a_value_stash_changed_meanwhile_is_not_overwritten(self):
        self.here("update tags set name='Beach day' where id=11")
        changes = self.plan()
        self.assertEqual(send.dry_run(self.stash, changes)[0][1], 'send')
        self.stash_sql("update tags set name='Seaside' where id=1")  # between the dry run and sending
        send.send(self.alc, self.stash, NAME, self.j, changes)
        self.assertEqual((self.stash_sql('select name from tags where id=1'), self.states(), self.writes()), ([('Seaside',)], ['changed'], 0))
        self.assertEqual(self.agreed('tag', 11, 'name'), 'Beach', 'the sync asks for a choice')

    def test_stash_having_the_same_value_already_needs_no_write(self):
        self.here("update tags set name='Beach day' where id=11")
        self.stash_sql("update tags set name='Beach day' where id=1")
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual((self.states(), self.writes(), self.agreed('tag', 11, 'name')), (['sent'], 0, 'Beach day'))

    def test_an_id_that_names_something_else_now_is_never_written(self):
        self.here("update tags set name='Beach day' where id=11")
        # Stash restored from an old backup, or the item deleted and its id used again: same id, same name, another item.
        self.stash_sql('delete from tags where id=1')
        self.stash_sql("insert into tags(id,name,created_at,updated_at) values(1,'Beach','2026-06-01T00:00:00Z','2026-06-01T00:00:00Z')")
        self.assertEqual(send.dry_run(self.stash, self.plan())[0][1], 'reused')
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual((self.states(), self.writes()), (['reused'], 0))

    def test_an_item_gone_from_stash_is_not_written(self):
        self.here("update tags set name='Beach day' where id=11")
        self.stash_sql('delete from tags where id=1')
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual((self.states(), self.writes()), (['gone'], 0))

    def test_a_lost_key_stops_everything_and_nothing_counts_as_sent(self):
        self.here("update tags set name='Beach day' where id=11"); self.here("update tags set name='Woods' where id=12")
        self.control(key='a-new-key')
        self.assertRaises(send.KeyLost, send.dry_run, self.stash, self.plan())
        self.assertEqual(send.send(self.alc, self.stash, NAME, self.j, self.plan()), 0)
        self.assertEqual((self.states(), self.writes(), self.agreed('tag', 11, 'name')), (['waiting'], 0, 'Beach'))
        self.control(key=KEY)
        self.assertTrue(send.retry(self.alc, self.stash, NAME, self.j))
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual(self.stash_sql('select name from tags where id in (1,2) order by id'), [('Beach day',), ('Woods',)])
        self.assertEqual(self.writes(), 2)

    def test_a_write_whose_answer_was_lost_is_not_made_twice(self):
        self.here("update tags set name='Beach day' where id=11")
        self.control(fault='timeout_after')
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual((self.states(), self.writes(), self.agreed('tag', 11, 'name')), (['unsure'], 1, 'Beach'))
        self.assertTrue(send.retry(self.alc, self.stash, NAME, self.j))
        self.assertEqual((self.states(), self.writes(), self.agreed('tag', 11, 'name')), (['sent'], 1, 'Beach day'))

    def test_a_write_that_timed_out_without_landing_is_made_on_retry(self):
        self.here("update tags set name='Beach day' where id=11")
        self.control(fault='timeout_before')
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual((self.states(), self.writes()), (['unsure'], 0))
        self.assertTrue(send.retry(self.alc, self.stash, NAME, self.j))
        self.assertEqual((self.states(), self.writes(), self.stash_sql('select name from tags where id=1')), (['sent'], 1, [('Beach day',)]))
        self.assertEqual(self.j.execute('select attempts from sends').fetchone()[0], 2)

    def test_a_retry_after_stash_changed_the_value_becomes_a_choice(self):
        self.here("update tags set name='Beach day' where id=11")
        self.control(fault='timeout_before')
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.stash_sql("update tags set name='Seaside' where id=1")
        send.retry(self.alc, self.stash, NAME, self.j)
        self.assertEqual((self.states(), self.writes(), self.stash_sql('select name from tags where id=1')), (['changed'], 0, [('Seaside',)]))

    def test_a_refusal_is_kept_with_stashs_reason_and_the_rest_goes(self):
        self.here("update tags set name='Forest' where id=13")  # Stash allows no two tags with one name
        self.here("update scenes set title='Golden Evening' where id=31")
        self.assertEqual(send.send(self.alc, self.stash, NAME, self.j, self.plan()), 2)
        rows = self.j.execute('select kind,state,note from sends order by rowid').fetchall()
        self.assertEqual([(k, s) for k, s, _ in rows], [('scene', 'sent'), ('tag', 'refused')])
        self.assertIn("already exists", rows[1][2])
        self.assertEqual(self.agreed('tag', 13, 'name'), 'Lake')

    def test_a_batch_that_fails_halfway_keeps_what_was_sent_and_finishes_later(self):
        for i, n in ((11, 'One'), (12, 'Two'), (13, 'Three')): self.here('update tags set name=? where id=?', n, i)
        self.control(fault='fail_after', n=1)
        self.assertEqual(send.send(self.alc, self.stash, NAME, self.j, self.plan()), 1)
        self.assertEqual(self.states(), ['sent', 'unsure'])
        self.assertEqual(self.stash_sql('select name from tags order by id'), [('One',), ('Forest',), ('Lake',)])
        self.control(clear=True)
        self.assertTrue(send.retry(self.alc, self.stash, NAME, self.j))
        self.assertEqual(send.send(self.alc, self.stash, NAME, self.j, self.plan()), 1)
        self.assertEqual(self.stash_sql('select name from tags order by id'), [('One',), ('Two',), ('Three',)])
        self.assertEqual((self.writes(), self.plan()), (3, []))

    def test_plays_are_only_ever_added_and_never_twice(self):
        self.here("insert into history(person_id,scene_id,what,at) values(1,31,'play',1767261600),(1,32,'play',1767265200),(2,32,'play',1767268800)")
        changes = self.plan()
        self.assertEqual([(c.stash_id, c.after) for c in changes], [('1', 1767261600), ('2', 1767265200)], "only the owner's, and only newer ones")
        self.control(fault='timeout_after')
        send.send(self.alc, self.stash, NAME, self.j, changes)
        send.retry(self.alc, self.stash, NAME, self.j)
        send.send(self.alc, self.stash, NAME, self.j, self.plan())  # sending again finds them there
        self.assertEqual(self.stash_sql('select scene_id,view_date from scenes_view_dates order by view_date'),
                         [(1, '2025-01-01T10:00:00Z'), (1, '2026-01-01T10:00:00Z'), (2, '2026-01-01T11:00:00Z')])
        self.assertEqual(self.writes(), 2)

    def test_only_the_owners_rating_is_sent(self):
        self.here("insert into ratings values(1,'scene',31,80),(2,'scene',31,20)")
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.assertEqual(self.stash_sql('select rating from scenes where id=1'), [(80,)])
        self.assertEqual(self.agreed('scene', 31, 'rating@1'), 80)

    def test_undo_before_sending_sends_nothing_and_after_sending_sends_the_old_value_back(self):
        self.here("update tags set name='Beach day' where id=11")
        self.here("update tags set name='Beach' where id=11")  # undone in Alcova before anything went
        self.assertEqual(self.plan(), [])
        self.here("update tags set name='Beach day' where id=11")
        send.send(self.alc, self.stash, NAME, self.j, self.plan())
        self.here("update tags set name='Beach' where id=11")  # undone after it went: a correction, sent like any change
        [c] = self.plan()
        self.assertEqual((c.before, c.after), ('Beach day', 'Beach'))
        send.send(self.alc, self.stash, NAME, self.j, [c])
        self.assertEqual((self.stash_sql('select name from tags where id=1'), self.writes()), ([('Beach',)], 2))

    def test_a_field_waiting_for_a_choice_or_an_item_gone_is_not_planned(self):
        self.here("update scenes set title='Mine' where id=32")
        self.here("insert into stash_choices values(?,?,?,?,?,?,0)", NAME, 'scene', 32, 'title', '"Mine"', '"Theirs"')
        self.here("update tags set name='Beach day' where id=11")
        self.here("update stash_links set gone_at=1 where kind='tag' and stash_id='1'")
        self.assertEqual(self.plan(), [])

if __name__ == '__main__': unittest.main()
