"""Picks 12 scenes of mixed formats that StashDB knows, to use as "new" files."""
import sqlite3,json,random,sys
c=sqlite3.connect('file:data/stash-source.sqlite?mode=ro',uri=True); random.seed(11)
out=[]
for codec,lo,hi,n in [('h264',700,800,4),('h264',1000,1100,3),('hevc',700,800,2),('hevc',1000,1100,1),('h264',2000,2300,1),('wmv3',1,600,1)]:
    rows=c.execute("""select s.id,f.id,d.path||'/'||f.basename,v.duration,f.size,x.stash_id from scenes s join scenes_files sf on sf.scene_id=s.id and sf."primary"=1 join files f on f.id=sf.file_id join folders d on d.id=f.parent_folder_id
     join video_files v on v.file_id=f.id join scene_stash_ids x on x.scene_id=s.id and x.endpoint like '%stashdb.org%' where v.video_codec=? and v.height between ? and ? and v.duration between 1200 and 2700 order by s.id""",(codec,lo,hi)).fetchall()
    for r in random.sample(rows,n): out.append(dict(scene=r[0],file=r[1],rel=r[2][len('/data/'):],duration=r[3],size=r[4],stashdb=r[5],kind=f'{codec} {lo}'))
json.dump(out,open(sys.argv[1]+'/sample.json','w'))
for o in out: print(o['scene'],o['kind'],round(o['duration']/60),'min',round(o['size']/1e6),'MB')
