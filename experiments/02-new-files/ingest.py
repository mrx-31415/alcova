"""Processes them as new arrivals and compares the result with Stash."""
import json,sys,subprocess,os,shutil,sqlite3,collections,time
S,I,which,name=sys.argv[1:5]; F=json.load(open(S+'/sample.json')); F=F if which=='all' else [F[int(which)]]
for x in ('library.db-wal','library.db-shm'): 
    if os.path.exists(f'{I}/{x}'): os.remove(f'{I}/{x}')
shutil.copy(S+'/clean.db',I+'/library.db')
for d in ('thumbs','sprites','previews','covers'): shutil.rmtree(f'{I}/{d}',ignore_errors=True)
for f in F:
    fd=os.open(os.environ['MEDIA']+f['rel'],os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_DONTNEED); os.close(fd)
c0=os.times(); r=subprocess.run(['target/release/alcova-prototype','--data',I,'ingest',*[f['rel'] for f in F]],stdout=subprocess.PIPE,stderr=open(S+'/ingest.err','w')); c1=os.times()
if r.returncode: print(open(S+'/ingest.err').read()[-1500:]); sys.exit(1)
o=json.loads(r.stdout.splitlines()[-1]); json.dump(o,open(f'{S}/{name}.json','w'))
print(f"total {o['total']:.1f} s for {len(F)} file(s), cpu {c1.children_user+c1.children_system-c0.children_user-c0.children_system:.0f} s")
by=collections.OrderedDict()
for s in o['steps']: by.setdefault(s['what'],[]).append(s)
for k,v in by.items():
    t=sorted(x['secs'] for x in v); print(f"  {k:18} n={len(t):3} median {t[len(t)//2]:7.3f}s max {t[-1]:7.3f}s   last done at {max(x['start']+x['secs'] for x in v):6.1f}s  failed={sum(not x['ok'] for x in v)}")
c=sqlite3.connect(f'file:{I}/library.db?mode=ro',uri=True); src=sqlite3.connect('file:data/stash-source.sqlite?mode=ro',uri=True)
print('lookups',c.execute('select state,note,count(*) from lookups group by 1,2').fetchall(),'failed jobs',c.execute("select kind,error from jobs where state='failed'").fetchall())
for f in F:
    d,n=f['rel'].rsplit('/',1) if '/' in f['rel'] else ('',f['rel'])
    fid,ph,os_=c.execute('select f.id,f.phash,f.oshash from files f join folders d on d.id=f.folder_id where d.path=? and f.name=?',(d,n)).fetchone()
    sid=c.execute('select id from scenes where file_id=?',(fid,)).fetchone()[0]
    sp=src.execute("select fingerprint from files_fingerprints where file_id=? and type='phash'",(f['file'],)).fetchone()[0]; so=src.execute("select fingerprint from files_fingerprints where file_id=? and type='oshash'",(f['file'],)).fetchone()[0]
    ext=c.execute('select ext_id,state from lookups where scene_id=?',(sid,)).fetchone()
    q=lambda db,i:(lambda r:[r[0],r[1],r[2]])(db.execute("select s.title,s.date,(select name from studios where id=s.studio_id) from scenes s where id=?",(i,)).fetchone())
    P=lambda db,t,i:{r[0] for r in db.execute(f'select performer_id from {t} where scene_id=?',(i,))}
    a,b=q(c,sid),q(src,f['scene']); p1,p2=P(c,'scene_performers',sid),P(src,'performers_scenes',f['scene']); T=c.execute('select count(*) from scene_tags where scene_id=?',(sid,)).fetchone()[0]
    print(f"  {f['kind']:10} phash bits off {bin((ph^sp)&(2**64-1)).count('1')} oshash same {os_==so} | {ext and ext[1]} same StashDB id {bool(ext) and ext[0]==f['stashdb']} | same title {a[0]==b[0]} date {a[1]==b[1]} studio {a[2]==b[2]} performers {p1==p2} ({len(p1)}/{len(p2)}) tags {T}")
