"""Removes those scenes from a throwaway copy of the database."""
import sqlite3,json,sys
S,db=sys.argv[1:3]; F=json.load(open(S+'/sample.json')); c=sqlite3.connect(db)
for f in F:
    s,i=f['scene'],f['file']
    ids=[r[0] for r in c.execute('select file_id from scene_files where scene_id=?',(s,))]
    for t in ('scene_details','scene_files','scene_tags','scene_performers','markers','scene_sources','lookups'): c.execute(f'delete from {t} where scene_id=?',(s,))
    c.execute('delete from scenes_fts where rowid=?',(s,)); c.execute("delete from external_ids where kind='scene' and local_id=?",(s,)); c.execute('delete from scenes where id=?',(s,))
    for x in ids: c.execute('delete from files where id=?',(x,))
c.commit()
