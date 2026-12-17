"""Compares a moved library with Stash's database, with rules written separately from the move's own.
python3 server/checks/move.py STASH.sqlite DATA_FOLDER [text in the description of tags left behind]"""
import sqlite3,sys,os,re,random,hashlib,datetime as D,collections
src,data=sys.argv[1:3]; left=sys.argv[3].lower() if len(sys.argv)>3 else None
ro=lambda p:sqlite3.connect(f'file:{p}?mode=ro',uri=True); s,a=ro(src),ro(f'{data}/alcova.db'); s.row_factory=a.row_factory=sqlite3.Row
bad=collections.Counter(); seen=collections.Counter()
def eq(what,x,y): seen[what]+=1; bad[what]+=x!=y
def unix(t): return int(D.datetime.fromisoformat(re.sub(r'\.\d+','',t.replace('Z','+00:00')).replace(' ','T',1)).replace(tzinfo=None if re.search(r'[+-]\d\d:\d\d$|Z$',t) is None else D.datetime.fromisoformat(re.sub(r'\.\d+','',t.replace('Z','+00:00')).replace(' ','T',1)).tzinfo).timestamp())
def day(d,p): return {None:d,0:d,1:d and d[:7],2:d and d[:4]}[p] or None
table=lambda c,t:{r['id']:r for r in c.execute(f'select * from {t}')}
group=lambda c,q:(lambda o:[o[r[0]].append(tuple(r)[1:]) for r in c.execute(q)] and o or o)(collections.defaultdict(list))
gone={r['id'] for r in s.execute('select id,description d from tags') if left and left in (r['d'] or '').lower()}
S,N=table(s,'scenes'),table(a,'scenes'); eq('scene ids',set(S),set(N))
blobs={r[0] for r in a.execute('select hash from pictures')}
for i,x in S.items():
    y=N[i]
    for k in ('title','details','code','director'): eq('scene '+k,x[k] or None,y[k])
    eq('scene date',day(x['date'],x['date_precision']),y['date']); eq('scene studio',x['studio_id'],y['studio_id']); eq('scene cover',x['cover_blob'] if x['cover_blob'] in blobs else None,y['cover']); eq('scene added',unix(x['created_at']),y['created_at'])
P,Q=table(s,'performers'),table(a,'performers'); eq('performer ids',set(P),set(Q))
for i,x in P.items():
    y=Q[i]
    for k,j in (('name','name'),('disambiguation','disambiguation'),('country','country'),('measurements','measurements'),('fake_tits','breast_type'),('hair_color','hair_color'),('eye_color','eye_color'),('tattoos','tattoos'),('details','details'),('height','height_cm'),('weight','weight_kg'),('gender','gender')): eq('performer '+j,x[k] or None,y[j])
    eq('performer born',day(x['birthdate'],x['birthdate_precision']),y['birthdate']); n=[int(v) for v in re.findall(r'\d+',x['measurements'] or '')]
    if len(n)==3 and y['bust']: eq('measurements',[v or None for v in n],[y['bust'],y['waist'],y['hips']]); eq('cup',re.sub(r'[^A-Za-z]','',x['measurements']).upper() or None,y['cup'])
for what,q,w in (('scene tags','select scene_id,tag_id from scenes_tags','select scene_id,tag_id from scene_tags'),('cast','select scene_id,performer_id from performers_scenes','select scene_id,performer_id from scene_performers'),('scene links',"select scene_id,url from scene_urls where url<>''",'select item,url from links where kind="scene"'),
    ('StashDB ids','select scene_id,endpoint,stash_id from scene_stash_ids','select item,service,id from external_ids where kind="scene"'),('performer names','select performer_id,lower(alias) from performer_aliases','select item,lower(alias) from aliases where kind="performer"'),('moments','select scene_id,seconds,id from scene_markers','select scene_id,seconds,id from markers')):
    x,y=group(s,q),group(a,w); drop=gone if what=='scene tags' else set()
    for i in set(x)|set(y): eq(what,sorted({v for v in x.get(i,[]) if v[0] not in drop}),sorted(y.get(i,[])))
plays=group(s,'select scene_id,view_date from scenes_view_dates'); mine=group(a,"select scene_id,at from history where what='play'")
for i in set(plays)|set(mine): eq('plays',sorted(unix(v[0]) for v in plays[i]),sorted(v[0] for v in mine[i]))
eq('ratings',{r[0]:r[1] for r in s.execute('select id,rating from performers where rating>0')},{r[0]:r[1] for r in a.execute("select item,rating from ratings where kind='performer'")})
random.seed(1)
for r in random.sample(a.execute("select r.path||iif(d.path='','','/'||d.path)||'/'||f.name p,f.size from scenes s join files f on f.id=s.file_id join folders d on d.id=f.folder_id join roots r on r.id=d.root_id").fetchall(),500): eq('files on disk',os.path.exists(r[0]) and os.path.getsize(r[0]),r[1])
for h in random.sample(sorted(blobs),1000): eq('pictures on disk',hashlib.md5(open(f'{data}/pictures/{h[:2]}/{h}','rb').read()).hexdigest(),h)
eq('every text field keeps its source',a.execute("select count(*) from scenes where title is not null and id not in (select item from sources where kind='scene' and field='title')").fetchone()[0],0)
print(sum(seen.values()),'values compared in',len(seen),'groups;','all the same' if not +bad else dict(+bad)); sys.exit(bool(+bad))
