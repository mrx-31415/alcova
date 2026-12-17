"""Grows a copy of the library tenfold, with each copy matching differently."""
import sqlite3,sys,time,random
db=sys.argv[1]; t=time.time(); c=sqlite3.connect(db); c.executescript("pragma journal_mode=off; pragma synchronous=off; pragma cache_size=-400000;")
O=1000000
for k in range(1,10):
    o=k*O
    # Shift tags, performers and studios around per copy, so the copies aren't identical in what they match.
    c.execute(f"insert into folders(id,path,mtime_ns) select id+{o}, 'copy{k}/'||path, mtime_ns from folders where id<{O}")
    c.execute(f"insert into files select id+{o},folder_id+{o},name,size+{k},mtime_ns,null,duration,video_codec,audio_codec,width,height,frame_rate,bit_rate,oshash,phash,missing_since from files where id<{O}")
    c.execute(f"insert into scenes select id+{o},title||' {k}',date,rating,studio_id,organized,created_at-{k*37},abs(random())%4*(play_count>0),last_played,o_count,file_id+{o},cover,duration+{k}*0.37,height,size+{k},'copy{k}/'||path,marker_count from scenes where id<{O}")
    c.execute(f"insert into scene_files select scene_id+{o},file_id+{o} from scene_files where scene_id<{O}")
    c.execute(f"insert into scene_tags select scene_id+{o},tag_id from scene_tags where scene_id<{O} and (scene_id*31+tag_id*17+{k})%10<>0")
    c.execute(f"insert into scene_performers select scene_id+{o},performer_id from scene_performers where scene_id<{O}")
    c.execute(f"insert into markers select id+{o},scene_id+{o},title,seconds,end_seconds,tag_id from markers where id<{O}")
    c.execute(f"insert into scenes_fts(rowid,title,performers,studio,path,details) select rowid+{o},title,performers,studio,path,details from scenes_fts where rowid<{O}")
c.commit(); c.execute('analyze'); c.commit()
print({n:c.execute(f'select count(*) from {n}').fetchone()[0] for n in ('scenes','scene_tags','scene_performers','markers')},f'{time.time()-t:.0f} s')
