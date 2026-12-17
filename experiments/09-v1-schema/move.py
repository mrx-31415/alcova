"""Moves a whole Stash database into the proposed schema and checks that nothing is left behind."""
import sqlite3,sys,time,re,os
SRC=sys.argv[1] if len(sys.argv)>1 else 'data/stash-source.sqlite'; OUT='data/v1-test.db'
for x in ('','-wal','-shm'):
    if os.path.exists(OUT+x): os.remove(OUT+x)
t0=time.time(); c=sqlite3.connect(OUT,uri=True); c.execute('pragma journal_mode=off'); c.execute('pragma synchronous=off'); c.executescript(open('server/migrations/001.sql').read())
c.execute('attach ? as s',(f'file:{SRC}?mode=ro',)); one=lambda q,*a:c.execute(q,a).fetchone()[0]
def partial(d,p): return None if not d else d[:{0:10,1:7,2:4}.get(p or 0,10)]
def size(m):
    "34C-25-36, also without a cup or with only the first part"
    g=re.match(r'^\s*(\d{2,3})\s*([A-Za-z]{0,4})\s*(?:-\s*(\d{2,3})\s*-\s*(\d{2,3}))?\s*$',m or ''); return g.groups() if g else (None,)*4
for i,k in enumerate(('bust','cup','waist','hips')): c.create_function(k,1,lambda m,i=i:(lambda v:v if v is None else (v.upper() or None) if i==1 else int(v))(size(m)[i]),deterministic=True)
c.create_function('partial',2,partial,deterministic=True)
U=lambda x:f"coalesce(unixepoch({x}),0)"
c.executescript(f"""
begin;
insert into people(id,name,role,can_edit,created_at) values(1,'Owner','admin',1,unixepoch());
insert into libraries(id,name) values(1,'Main');
insert into roots select row_number() over (order by path),1,path from s.folders where parent_folder_id is null and zip_file_id is null;
insert into folders(id,root_id,path) select f.id,r.id,ltrim(substr(f.path,length(r.path)+1),'/') from s.folders f join main.roots r on f.path=r.path or substr(f.path,1,length(r.path)+1)=r.path||'/' where f.zip_file_id is null;
insert into files(id,folder_id,name,size,mtime_ns,added_at,duration,container,video_codec,audio_codec,width,height,frame_rate,bit_rate)
  select f.id,f.parent_folder_id,f.basename,f.size,{U('f.mod_time')}*1000000000,{U('f.created_at')},v.duration,v.format,v.video_codec,v.audio_codec,v.width,v.height,v.frame_rate,v.bit_rate from s.files f join s.video_files v on v.file_id=f.id;
insert into fingerprints select file_id,type,case when type='phash' then printf('%016x',fingerprint) else cast(fingerprint as text) end from s.files_fingerprints where file_id in (select id from main.files);
insert or ignore into pictures(hash) select checksum from s.blobs;
insert into studios select id,name,null,nullif(details,''),image_blob,{U('created_at')},{U('updated_at')} from s.studios; update main.studios set parent_id=(select parent_id from s.studios x where x.id=main.studios.id);
insert into tags select id,name,nullif(sort_name,''),nullif(description,''),image_blob,{U('created_at')},{U('updated_at')} from s.tags;
insert into tag_parents select parent_id,child_id from s.tags_relations;
insert into performers select id,name,nullif(disambiguation,''),gender,partial(birthdate,birthdate_precision),partial(death_date,death_date_precision),partial(career_start,career_start_precision),partial(career_end,career_end_precision),nullif(country,''),nullif(ethnicity,''),nullif(eye_color,''),nullif(hair_color,''),
  height,weight,nullif(measurements,''),bust(measurements),cup(measurements),waist(measurements),hips(measurements),nullif(fake_tits,''),penis_length,circumcised,nullif(tattoos,''),nullif(piercings,''),nullif(details,''),image_blob,{U('created_at')},{U('updated_at')} from s.performers;
insert into scenes select id,nullif(title,''),partial(date,date_precision),partial(production_date,production_date_precision),nullif(code,''),nullif(director,''),nullif(details,''),studio_id,organized,cover_blob,(select file_id from s.scenes_files where scene_id=x.id order by "primary" desc limit 1),{U('created_at')},{U('updated_at')} from s.scenes x;
insert into scene_files select file_id,scene_id from s.scenes_files;
insert into scene_tags select scene_id,tag_id from s.scenes_tags order by 1,2; insert into scene_performers select scene_id,performer_id from s.performers_scenes order by 1,2; insert into performer_tags select performer_id,tag_id from s.performers_tags;
insert into markers select id,scene_id,seconds,end_seconds,nullif(title,''),primary_tag_id,{U('created_at')} from s.scene_markers; insert or ignore into marker_tags select scene_marker_id,tag_id from s.scene_markers_tags;
insert into progress select 1,id,coalesce(resume_time,0),coalesce(play_duration,0),{U('updated_at')} from s.scenes where coalesce(resume_time,0)>0 or coalesce(play_duration,0)>0;
insert into history(person_id,scene_id,what,at) select 1,scene_id,'play',unixepoch(view_date) from s.scenes_view_dates union all select 1,scene_id,'o',unixepoch(o_date) from s.scenes_o_dates;
insert into saved_filters select id,1,lower(mode),name,json_object('stash',json_object('find',json(cast(find_filter as text)),'object',json(cast(object_filter as text)))) from s.saved_filters;
insert into sources select 'scene',x.id,f.value,'stash',unixepoch() from s.scenes x,json_each('["title","date","studio_id","cover","details"]') f;
insert into scenes_fts(rowid,title,performers,studio,path,details) select s.id,coalesce(s.title,''),coalesce((select group_concat(p.name,' ') from main.scene_performers x join main.performers p on p.id=x.performer_id where x.scene_id=s.id),''),coalesce((select name from main.studios where id=s.studio_id),''),(select d.path||'/'||f.name from main.files f join main.folders d on d.id=f.folder_id where f.id=s.file_id),coalesce(s.details,'') from main.scenes s;
""")
for k in ('scene','performer','studio','tag'):
    if k!='scene': c.execute(f"insert or ignore into aliases select '{k}',{k}_id,alias from s.{k}_aliases where alias<>''")
    if k!='tag': c.execute(f"insert into links select '{k}',{k}_id,row_number() over (partition by {k}_id order by position,url)-1,url from s.{k}_urls")
    c.execute(f"insert into external_ids select '{k}',{k}_id,endpoint,stash_id,unixepoch(updated_at) from s.{k}_stash_ids"); c.execute(f"insert into custom_fields select '{k}',{k}_id,field,value from s.{k}_custom_fields")
    if k!='tag': c.execute(f"insert into ratings select 1,'{k}',id,rating from s.{k}s where rating between 1 and 100")
    if k!='scene': c.execute(f"insert into favorites select 1,'{k}',id from s.{k}s where favorite")
# Tags a plugin worked out from measurements are left behind, because Alcova works that out itself.
LEFT="select id from s.tags where description like '%Managed By: PBC Plugin%'"
for t in ('performer_tags','scene_tags','marker_tags'): c.execute(f'delete from main.{t} where tag_id in ({LEFT})')
c.execute(f'delete from main.tags where id in ({LEFT})')
c.commit(); c.execute('analyze main'); print(f'moved in {time.time()-t0:.1f} s, {os.path.getsize(OUT)>>20} MB')
bad=0
def same(what,a,b):
    global bad; x,y=one(a),one(b); bad+=x!=y; print('ok  ' if x==y else 'DIFF',what,x,'' if x==y else f'(Stash {y})')
for ours,theirs in (('scenes','scenes'),('performers','performers'),('studios','studios'),('tags','tags'),('files','video_files'),('folders','folders'),('scene_files','scenes_files'),('scene_tags','scenes_tags'),('scene_performers','performers_scenes'),('performer_tags','performers_tags'),('markers','scene_markers'),('marker_tags','scene_markers_tags'),('tag_parents','tags_relations'),('pictures','blobs'),('saved_filters','saved_filters')): same(ours,f'select count(*) from main.{ours}',f'select count(*) from s.{theirs}'+{'folders':' where zip_file_id is null','tags':f' where id not in ({LEFT})','performers_tags':f' where tag_id not in ({LEFT})'}.get(theirs,''))
for t,f in (('aliases','{}_aliases'),('links','{}_urls'),('external_ids','{}_stash_ids'),('custom_fields','{}_custom_fields')):
    for k in ('scene','performer','studio','tag'):
        if one('select count(*) from s.sqlite_master where name=?',f.format(k)): same(f'{k} {t}',f"select count(*) from main.{t} where kind='{k}'",f"select count({'distinct '+k+'_id||char(0)||lower(alias)' if t=='aliases' else '*'}) from s.{f.format(k)}"+(" where alias<>''" if t=='aliases' else '')+(f' and tag_id not in ({LEFT})' if (t,k)==('aliases','tag') else f' where tag_id not in ({LEFT})' if k=='tag' else ''))
same('plays',"select count(*) from history where what='play'",'select count(*) from s.scenes_view_dates'); same('o',"select count(*) from history where what='o'",'select count(*) from s.scenes_o_dates')
same('scene ratings',"select count(*) from ratings where kind='scene'",'select count(*) from s.scenes where rating is not null'); same('performer ratings',"select count(*) from ratings where kind='performer'",'select count(*) from s.performers where rating is not null')
same('watched seconds','select cast(sum(watched) as int) from progress','select cast(sum(play_duration) as int) from s.scenes')
for col in ('title','date','code','director','details','studio_id','organized'): same('scene '+col,f"select count({col}) from main.scenes",f"select count({'nullif('+col+',%s)'%chr(39)*1+chr(39)+')' if False else col}) from s.scenes where {col} is not null and {col}<>''")
for a,b in (('birthdate','birthdate'),('height_cm','height'),('weight_kg','weight'),('measurements','measurements'),('breast_type','fake_tits'),('career_start','career_start'),('country','country'),('tattoos','tattoos'),('details','details')): same('performer '+a,f'select count({a}) from main.performers',f"select count(*) from s.performers where {b} is not null and {b}<>''")
print('measurements split:',c.execute('select count(measurements),count(bust),count(cup),count(waist),count(hips) from main.performers').fetchone()); print('broken references:',c.execute('pragma main.foreign_key_check').fetchall()[:5])
used=set(re.findall(r'\bs\.(\w+)',open(__file__).read()))|{f'{k}_{x}' for k in('scene','performer','studio','tag') for x in('aliases','urls','stash_ids','custom_fields')}
print('not moved, kept in the archive:',{r[0]:n for r in c.execute("select name from s.sqlite_master where type='table' and name not like 'sqlite_%'").fetchall() if r[0] not in used and (n:=one(f'select count(*) from s."{r[0]}"'))})
print('\ntimings'); 
def T(n,q,*a):
    b=[]
    for _ in range(5): t=time.perf_counter(); r=c.execute(q,a).fetchall(); b.append((time.perf_counter()-t)*1000)
    print(f'  {n:52}{min(b):7.1f} ms, {len(r)} rows')
p=one('select performer_id from scene_performers group by 1 order by count(*) desc limit 1')
T('one performer with age at every scene',"select s.id,s.date,cast((julianday(s.date)-julianday(p.birthdate))/365.2425 as int) from scene_performers x join main.scenes s on s.id=x.scene_id join main.performers p on p.id=x.performer_id where x.performer_id=?",p)
T('load personal columns for the index',"select s.id,r.rating,(select count(*) from history h where h.person_id=1 and h.scene_id=s.id and h.what='play') from main.scenes s left join ratings r on r.person_id=1 and r.kind='scene' and r.item=s.id")
T('load which library each scene is in','select distinct sf.scene_id,r.library_id from main.scene_files sf join main.files f on f.id=sf.file_id join main.folders d on d.id=f.folder_id join roots r on r.id=d.root_id')
c.execute('pragma foreign_keys=on'); n=one("select count(*) from custom_fields"); x=one('select max(id) from main.scenes'); c.execute('delete from main.scenes where id=?',(x,)); print('deleting a scene clears its rows:',all(one(f"select count(*) from main.{t} where kind='scene' and item=?",x)==0 for t in('links','external_ids','custom_fields','sources','ratings')),one('select count(*) from main.scene_tags where scene_id=?',x)==0); c.rollback()
print('\nproblems:',bad)
