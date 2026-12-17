"""What SQLite alone needs for counts, hierarchies and bulk edits at that size."""
import sqlite3,time,sys,shutil,os
S=sys.argv[1]
def T(n,f,k=3):
    r=[]
    for _ in range(k): t=time.perf_counter(); x=f(); r.append((time.perf_counter()-t)*1000)
    print(f'{n:58} {min(r):8.1f} ms',flush=True); return x
c=sqlite3.connect('file:data/big/library.db?mode=ro',uri=True); c.execute('pragma mmap_size=1000000000'); c.execute('pragma cache_size=-200000')
T('tag page: all tags with scene counts',lambda:c.execute('select t.id,t.name,count(st.scene_id) n from tags t left join scene_tags st on st.tag_id=t.id group by t.id order by n desc').fetchall())
T('performer page: all with counts',lambda:c.execute('select p.id,p.name,count(x.scene_id) n from performers p left join scene_performers x on x.performer_id=p.id group by p.id order by n desc').fetchall())
T('live counts: tags within a 76k-scene result',lambda:c.execute('select tag_id,count(*) from scene_tags where scene_id in (select id from scenes where duration>=1200 limit 76000) group by 1').fetchall(),2)
print('tags',c.execute('select count(*) from tags').fetchone()[0],'tag parents',c.execute('select count(*) from tag_parents').fetchone()[0])
p=c.execute('select parent_id from tag_parents group by 1 order by count(*) desc').fetchone()
if p: T('tag with all sub-tags (hierarchy)',lambda:c.execute('with recursive t(i) as (select ? union select child_id from tag_parents join t on parent_id=i) select count(distinct scene_id) from scene_tags where tag_id in t',p).fetchall())
shutil.copy('data/big/library.db',S+'/edit.db')
e=sqlite3.connect(S+'/edit.db'); e.executescript('pragma journal_mode=wal; pragma synchronous=normal;')
ids=[r[0] for r in e.execute('select id from scenes order by random() limit 5000')]
rare=e.execute('select tag_id from scene_tags group by 1 order by count(*) limit 1').fetchone()[0]
T('edit: add a tag to 5,000 random scenes',lambda:(e.executemany('insert or ignore into scene_tags values(?,?)',[(i,rare) for i in ids]),e.commit()),1)
T('edit: remove it again',lambda:(e.executemany('delete from scene_tags where scene_id=? and tag_id=?',[(i,rare) for i in ids]),e.commit()),1)
T('edit: rating on 5,000 scenes',lambda:(e.executemany('update scenes set rating=80 where id=?',[(i,) for i in ids]),e.commit()),1)
