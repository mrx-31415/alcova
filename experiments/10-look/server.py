"""Serves the design with the real library behind them. It can only read: server.py [port]"""
import collections,http.client,json,os,random,re,sqlite3,subprocess,sys,threading,tomllib,urllib.parse as U
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from PIL import Image,ImageOps
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'../09-v1-schema')); from body import body,CUP
# Tags that a plugin worked out from measurements. Alcova does that itself.
MANAGED="coalesce(description,'') like '%Managed By: PBC Plugin%'"
HERE=os.path.dirname(os.path.abspath(__file__)); PORT=int(sys.argv[1]) if len(sys.argv)>1 else 8591; APP=int(os.environ.get('APP','8590'))
TOKEN=open('data/token').read().strip(); CFG=tomllib.load(open('data/config.toml','rb')); BLOBS=CFG['stash_blobs']; PICS='data/look-pics'; os.makedirs(PICS,exist_ok=True)
READ_ONLY={'/d/markers','/api/v1/scenes/query','/api/v1/scenes/facets','/api/v1/names'}
TYPES={'.html':'text/html; charset=utf-8','.css':'text/css','.js':'text/javascript','.woff2':'font/woff2'}
L=threading.local()
def db(q,*a):
    if not hasattr(L,'c'): L.c=sqlite3.connect('file:data/stash-source.sqlite?mode=ro',uri=True); L.c.row_factory=sqlite3.Row
    return [dict(r) for r in L.c.execute(q,a)]
def size(m):
    g=re.match(r'^\s*(\d{2,3})\s*([A-Za-z]{0,4})\s*(?:-\s*(\d{2,3})\s*-\s*(\d{2,3}))?\s*$',m or ''); return (int(g[1]),g[2].upper() or None,int(g[3] or 0) or None,int(g[4] or 0) or None) if g else (None,)*4
TYPE={'Fake':'Fake','Natural':'Natural'}
def performers():
    n={r['p']:r['n'] for r in db('select performer_id p,count(*) n from performers_scenes group by 1')}; out=[]; tags={}
    for r in db(f'select performer_id p,tag_id t from performers_tags where tag_id not in (select id from tags where {MANAGED})'): tags.setdefault(r['p'],[]).append(r['t'])
    for r in db('select id,name,gender,birthdate,death_date,country,hair_color hair,height,measurements,fake_tits,rating,favorite,image_blob pic from performers'):
        r['bust'],r['cup'],r['waist'],r['hips']=size(r['measurements']); r['step']=CUP.get(r['cup']); r['scenes']=n.get(r['id'],0); r['tags']=tags.get(r['id'],[]); r['body']=body(r['height'],r['measurements']); r['type']=TYPE.get(r.pop('fake_tits')); out.append(r)
    return out
ALL=performers()
COVER={r['id']:r['cover_blob'] for r in db('select id,cover_blob from scenes where cover_blob is not null')}
def everything():
    "Names and other names of everything, for searching all kinds at once."
    out=[]
    for kind,t,n in (('performers','performer','select performer_id,count(*) from performers_scenes group by 1'),('tags','tag','select tag_id,count(*) from scenes_tags group by 1'),('studio','studio','select studio_id,count(*) from scenes where studio_id is not null group by 1')):
        num=dict(tuple(r.values()) for r in db(n)); alias={}
        for r in db(f'select {t}_id i,alias from {t}_aliases'): alias.setdefault(r['i'],[]).append(r['alias'])
        for r in db(f"select id,name{',image_blob pic' if t=='performer' else ''} from {t}s"+(f' where not {MANAGED}' if t=='tag' else '')):
            if not r['name'].startswith('['): out.append((kind,r['id'],r['name'],r.get('pic'),num.get(r['id'],0),[r['name'].lower(),*(a.lower() for a in alias.get(r['id'],[]))],alias.get(r['id'],[])))
    return out
TAGS={r['id']:r['name'] for r in db("select id,name from tags where id in (select tag_id from performers_tags) and name not like '[%' and not "+MANAGED)}
def find(q):
    q=q.strip().lower(); out={'performers':[],'tags':[],'studio':[]}
    if not q: return out
    for kind,i,name,pic,n,low,alias in NAMES:
        best=min(((0 if x==q else 1 if x.startswith(q) else 2 if ' '+q in x else 3)+(1.5 if k else 0),k) for k,x in enumerate(low) if q in x) if any(q in x for x in low) else None
        if best: out[kind].append((best[0],-n,{'id':i,'name':name,'pic':pic,'scenes':n,'also':alias[best[1]-1] if best[1] else None}))
    return {k:[x[2] for x in sorted(v,key=lambda x:x[:2])[:8 if k=='tags' else 6]] for k,v in out.items()}
def performer(i):
    r=db('select * from performers where id=?',i)
    if not r: return None
    r=r[0]; r['bust'],r['cup'],r['waist'],r['hips']=size(r['measurements']); r['pic']=r.pop('image_blob'); r['body']=body(r['height'],r['measurements']); r['type']=TYPE.get(r['fake_tits'])
    r['aliases']=[x['alias'] for x in db('select alias from performer_aliases where performer_id=? order by 1',i)]; r['urls']=[x['url'] for x in db('select url from performer_urls where performer_id=? order by position',i)]
    return r
# Asking for a tag or studio includes what is below it, so everything counts for its parents too.
PARENTS={}
for r in db('select parent_id p,child_id c from tags_relations'): PARENTS.setdefault(r['c'],[]).append(r['p'])
OWNER={r['id']:[r['p']] for r in db('select id,parent_id p from studios where parent_id is not null')}
def above(i,up,known={}):
    k=(id(up),i)
    if k not in known:
        seen={i}; todo=[i]
        while todo:
            for p in up.get(todo.pop(),()):
                if p not in seen: seen.add(p); todo.append(p)
        known[k]=frozenset(seen)
    return known[k]
def widen(ids,up): return frozenset().union(*(above(i,up) for i in ids))
def grouped(q):
    out=collections.defaultdict(list)
    for a,b in (tuple(r.values()) for r in db(q)): out[a].append(b)
    return out
PEOPLE=grouped('select scene_id s,performer_id p from performers_scenes'); BORN={p['id']:p for p in ALL}; PNAME={p['id']:p['name'] for p in ALL}; SNAME={r['id']:r['name'] for r in db('select id,name from studios')}
SCENE={r['id']:r for r in db('select id,title,date,studio_id from scenes')}
def years(born,at):
    b=[int(x) for x in born[:10].split('-')]+[1,1]; a=[int(x) for x in at[:10].split('-')]+[1,1]; return a[0]-b[0]-((a[1],a[2])<(b[1],b[2]))
CAST=[(s,BORN[p],years(BORN[p]['birthdate'],SCENE[s]['date']) if BORN[p]['birthdate'] and SCENE[s]['date'] else None) for s,ps in PEOPLE.items() for p in ps]
FACT={'type':lambda p:p['type'],'hair':lambda p:(p['hair'] or '').lower(),**{k:(lambda p,k=k:p['body'][k]) for k in ('breasts','butt','shape')}}
def between(v,r): a,b=((r or [])+['',''])[:2]; return (a in('',None) and b in('',None)) or v is not None and (a in('',None) or v>=float(a)) and (b in('',None) or v<=float(b))
def with_performer(w):
    "Scenes where one and the same performer fits everything, with the age they had then."
    i=w.get('in',{}); o=w.get('out',{}); fits={p['id'] for p in ALL if between(p['height'],w.get('cm')) and between(p['step'],w.get('cup')) and between(p['hips'],w.get('hips')) and all(FACT[k](p) in v for k,v in i.items()) and not any(FACT[k](p) in v for k,v in o.items())}
    return sorted({s for s,p,a in CAST if p['id'] in fits and between(a,w.get('age'))})
def expand(n):
    if isinstance(n,list): return [expand(x) for x in n]
    if not isinstance(n,dict): return n
    if 'performer' in n: return {'field':'id','op':'any','value':with_performer(n['performer'])}
    return {k:expand(v) if k in('all','any','not','filter') else v for k,v in n.items()}
def load_markers():
    extra=grouped('select scene_marker_id m,tag_id t from scene_markers_tags'); names={r['id']:r['name'] for r in db('select id,name from tags')}; out=[]
    for r in db('select id,scene_id s,seconds t,title,primary_tag_id p,created_at c from scene_markers'):
        sc=SCENE[r['s']]; tags=frozenset([r['p'],*extra.get(r['id'],())]); who=PEOPLE.get(r['s'],[]); title=r['title'] or names[r['p']]
        out.append({'id':r['id'],'scene':r['s'],'t':r['t'],'title':title,'raw':tags,'tags':widen(tags,PARENTS),'performers':frozenset(who),'own':sc['studio_id'],'studio':above(sc['studio_id'],OWNER) if sc['studio_id'] else frozenset(),'date':sc['date'] or '','added':r['c'],'text':' '.join([title,*(names[t] for t in tags),sc['title'] or '',*(PNAME[p] for p in who)]).lower()})
    return out
MARKERS=load_markers()
def test(n):
    if 'all' in n: f=[test(x) for x in n['all']]; return lambda m:all(g(m) for g in f)
    if 'any' in n: f=[test(x) for x in n['any']]; return lambda m:any(g(m) for g in f)
    if 'not' in n: g=test(n['not']); return lambda m:not g(m)
    k=n['field']; v=frozenset(n['value']); assert k in('tags','performers','studio') ; return lambda m:not v.isdisjoint(m[k])
LAST={}
def markers(b):
    key=json.dumps([b.get('filter'),b.get('q'),b.get('sort')]); hit=LAST.get(key)
    if hit is None:
        f=test(b['filter']); w=(b.get('q') or '').lower().split(); hit=[m for m in MARKERS if f(m) and all(x in m['text'] for x in w)]; s=b.get('sort')
        if s=='random': random.Random(7).shuffle(hit)
        elif s=='title': hit.sort(key=lambda m:(m['title'].lower(),m['id']))
        else: hit.sort(key=lambda m:(m['date'] if s=='date' else m['added'],m['scene'],-m['t']),reverse=True)
        if len(LAST)>20: LAST.clear()
        LAST[key]=hit
    if b.get('facets'):
        out={}
        for k,f,names in (('tags',lambda m:m['raw'],TAG),('performers',lambda m:m['performers'],PNAME),('studio',lambda m:(m['own'],) if m['own'] else (),SNAME)): out[k]=[{'id':i,'name':names[i],'count':n} for i,n in collections.Counter(i for m in hit for i in f(m)).most_common()]
        return out
    o=int(b.get('offset',0)); return {'total':len(hit),'items':[{'id':m['id'],'scene':m['scene'],'t':m['t'],'title':m['title'],'in':SCENE[m['scene']]['title'],'performers':[{'id':p,'name':PNAME[p]} for p in sorted(m['performers'],key=lambda p:BORN[p]['gender']=='MALE')[:3]]} for m in hit[o:o+60]]}
HASH={r['s']:r['h'] for r in db("select x.scene_id s,cast(f.fingerprint as text) h from scenes_files x join files_fingerprints f on f.file_id=x.file_id where x.\"primary\" and f.type='oshash'")}
UP={}
for r in db('select parent_id p,child_id c from tags_relations order by parent_id'): UP.setdefault(r['c'],[]).append(r['p'])
TAG={r['id']:r['name'] for r in db('select id,name from tags')}; USED={r['t']:r['n'] for r in db('select tag_id t,count(*) n from scenes_tags group by 1')}
def top(t):
    "The name of the outermost parent, which is what a tag is grouped under."
    seen={t}
    while t in UP and (n:=next((p for p in UP[t] if p not in seen),None)): seen.add(n); t=n
    return TAG[t] if len(seen)>1 else None
def sprite(i):
    p=f"{CFG['stash_generated']}/vtt/{HASH.get(i)}_sprite.jpg"; return p if os.access(p,os.R_OK) else None
def scene(i):
    "What the prototype's own answer about a scene lacks."
    tags=[r['tag_id'] for r in db('select tag_id from scenes_tags where scene_id=?',i)]; p=sprite(i); wh=Image.open(p).size if p else None
    return {'tags':[{'id':t,'name':TAG[t],'group':top(t),'n':USED.get(t,0)} for t in tags if not TAG[t].startswith('[')],'urls':[r['url'] for r in db('select url from scene_urls where scene_id=? order by position',i)],
        'performers':db('select p.id,p.name,p.birthdate,p.image_blob pic,p.gender from performers_scenes x join performers p on p.id=x.performer_id where x.scene_id=?',i),'sprite':wh and {'w':wh[0]/9,'h':wh[1]/9}}
def tag_list():
    n=collections.Counter(); m=collections.Counter()
    for t in grouped('select scene_id s,tag_id t from scenes_tags').values(): n.update(widen(t,PARENTS))
    for x in MARKERS: m.update(x['tags'])
    al=grouped('select tag_id t,alias from tag_aliases'); return [{'id':r['id'],'name':r['name'],'scenes':n[r['id']],'markers':m[r['id']],'group':top(r['id']) or (r['name'] if r['id'] in HAS else None),'also':al.get(r['id'],[])} for r in db(f"select id,name from tags where not {MANAGED}") if not r['name'].startswith('[')]
HAS={p for v in PARENTS.values() for p in v}
TAGLIST=tag_list(); WIDE_N={t['id']:t['scenes'] for t in TAGLIST}; NAMES=[(k,i,n,p,WIDE_N.get(i,c) if k=='tags' else c,l,a) for k,i,n,p,c,l,a in everything()]
# Examples for filling in details. They come from the library, as if a service had answered with them.
COUNT=collections.Counter(p for ps in PEOPLE.values() for p in ps)
HELD={p['id'] for p in ALL if COUNT[p['id']]<2 and p['birthdate'] and p['measurements'] and p['pic'] and p['gender']!='MALE'}
def scene_fields(i):
    s=db('select id,title,code,date,details,studio_id from scenes where id=?',i)[0]; x=scene(i)
    return {'title':s['title'],'studio':{'id':s['studio_id'],'name':SNAME[s['studio_id']]} if s['studio_id'] else None,'date':s['date'],'performers':[{'id':p['id'],'name':p['name'],'pic':p['pic'],**({'fresh':True,'d':person_fields(p['id'])} if p['id'] in HELD else {})} for p in x['performers']],'tags':[{'id':t['id'],'name':t['name']} for t in x['tags']],'details':s['details'],'code':s['code'],'urls':x['urls'],'cover':i}
def person_fields(i):
    p=performer(i); return {k:p[k] for k in('name','aliases','birthdate','country','height','measurements','type','hair_color','eye_color','tattoos','piercings','details','urls')}|{'photo':p['pic']}
def near_of(i): return [s for s in SCENE if s!=i and SCENE[s]['date'] and SCENE[s]['studio_id']==SCENE[i]['studio_id'] and set(PEOPLE.get(s,()))&set(PEOPLE[i])]
def found(f,why='same file and length',sure=True): return {'source':'StashDB','why':why,'sure':sure,'fields':f}
def draft(kind,i,q):
    f=(scene_fields if kind=='scene' else person_fields)(i); now=dict(f); r={'found':[found(f,'same file and length' if kind=='scene' else 'same name')]}
    if 'gaps' in q:
        for k in('date','details','code') if kind=='scene' else('height','measurements','type','hair_color','eye_color','tattoos','details'): now[k]=None
        if kind=='scene': now['tags']=f['tags'][:3]
    if 'fresh' in q: now={'cover':i}
    if kind=='scene': r['file']=FILES.get(i)
    return {**r,'now':now}
def files():
    c=sqlite3.connect('file:data/library.db?mode=ro',uri=True); r={i:os.path.basename(p) for i,p in c.execute('select id,path from scenes') if p}; c.close(); return r
FILES=files()
sys.path.insert(0,os.path.join(HERE,'../11-file-names')); from names import words,glue,dates,FILLER
ONDAY=collections.defaultdict(list); WITH=grouped('select performer_id p,scene_id s from performers_scenes')
for s_ in SCENE.values():
    if s_['date']: ONDAY[s_['date'][:10]].append(s_['id'])
def facts(n,i):
    "Which facts about a scene are in a file name."
    s=SCENE[i]; g=glue(n); w=set(words(n)); t=[x for x in words(s['title']) if x not in FILLER]
    return {k for k,v in (('studio',any(len(glue(SNAME[x]))>2 and glue(SNAME[x]) in g for x in above(s['studio_id'],OWNER)) if s['studio_id'] else 0),('date',(s['date'] or '')[:10] in dates(n)),('performer',any(len(words(PNAME[p]))>1 and glue(PNAME[p]) in g for p in PEOPLE.get(i,()))),('title',len(t)>1 and sum(x in w for x in t)>=.8*len(t))) if v}
def byname(i):
    "What the name leads to: (certain, scenes). The length has to agree as well."
    n=os.path.splitext(FILES[i])[0]; g=glue(n); c={s for d in dates(n) for s in ONDAY.get(d,())}|{s for p,x in PNAME.items() if len(words(x))>1 and glue(x) in g for s in WITH.get(p,())}
    f={s:facts(n,s) for s in c if abs((DUR.get(s) or 0)-(DUR.get(i) or 1e9))<=5}; sure=[s for s in f if {'studio','date'}<=f[s] and f[s]&{'performer','title'}]
    if len(sure)==1: return True,[(sure[0],f[sure[0]])]
    return False,sorted(((s,x) for s,x in f.items() if len(x)>1),key=lambda x:-len(x[1]))[:3]
ORDER=('studio','date','performer','title')
def agree(x): x=[k for k in ORDER if k in x]; return 'file name: '+(', '.join(x[:-1])+' and '+x[-1] if len(x)>1 else x[0])+' agree, same length'
def newest():
    size={r['s']:r['h'] for r in db('select x.scene_id s,v.height h from scenes_files x join video_files v on v.file_id=x.file_id where x."primary"')}; out=[]; plan=['file','two','name','file','two','file','file','maybe','file','file','none','file']
    for r in db('select id from scenes where title<>"" and studio_id is not null and date is not null order by created_at desc limit 900'):
        i=r['id']
        if i not in FILES or not PEOPLE.get(i): continue
        n=len(out); want=plan[n]; anew=bool(set(PEOPLE[i])&HELD)
        if n in(1,2,5) and not anew or n not in(1,2,5) and anew: continue
        e={'id':i,'file':FILES[i],'duration':DUR.get(i),'height':size.get(i),'by':'name' if want in('name','maybe') else 'file','state':'done'}
        if want in('name','maybe','none'):
            sure,c=byname(i)
            if {'name':not sure or c[0][0]!=i,'maybe':sure or not c or c[0][0]!=i,'none':bool(c)}[want]: continue
            e['found']=[found(scene_fields(s),agree(x),sure) for s,x in c]; e['state']={'name':'done','maybe':'choice','none':'none'}[want]
        elif want=='two':
            near=sorted(near_of(i),key=lambda s:SCENE[s]['date'],reverse=True)[:1]; e['state']='choice'
            e['found']=[found(scene_fields(i),'similar pictures, same length' if near else 'similar pictures, but the length differs by 40 s',False)]+[found(scene_fields(s),'similar pictures, same length',False) for s in near]
        else: e['found']=[found(scene_fields(i))]
        out.append(e)
        if len(out)==len(plan): break
    return out
TEXT={i:set(words(s['title']))|set(words(SNAME.get(s['studio_id'],'')))|{w for p in PEOPLE.get(i,()) for w in words(PNAME[p])}|set((s['date'] or '').split('-')) for i,s in SCENE.items()}
def search(q):
    "Scenes by words, like a service's own search: the library stands in for it."
    w=[x for x in dict.fromkeys(words(q)) if x not in FILLER]
    if not w: return []
    best=sorted(((sum(x in t for x in w),i) for i,t in TEXT.items()),reverse=True)[:4]; return [found(scene_fields(i),f'{n} of {len(w)} words agree',False) for n,i in best if n>=max(min(2,len(w)),len(w)*.4)]
def addable(q):
    t=q.strip().lower(); r=random.Random(3)
    return {'here':[p for p in find(q)['performers'] if p['id'] not in HELD],'found':[found(person_fields(i),'same name' if PNAME[i].lower()==t else 'similar name',PNAME[i].lower()==t) for i in sorted((i for i in HELD if t in PNAME[i].lower()),key=lambda i:(PNAME[i].lower()!=t,PNAME[i]))[:5]] if len(t)>1 else [],'tryit':[PNAME[i] for i in r.sample(sorted(HELD),3)] if HELD else []}
def frame(i,t):
    "One picture cut out of the timeline sheet: small, but there at once."
    import io
    f=sprite(i); d=DUR.get(i)
    if not f or not d: raise FileNotFoundError
    im=Image.open(f); w,h=im.width/9,im.height/9; k=min(80,int(81*t/d)); b=io.BytesIO(); im.crop((int(k%9*w),int(k//9*h),int((k%9+1)*w),int((k//9+1)*h))).convert('RGB').save(b,'JPEG',quality=80); return b.getvalue()
DUR={r['s']:r['d'] for r in db('select x.scene_id s,v.duration d from scenes_files x join video_files v on v.file_id=x.file_id where x."primary"')}
MAKING=threading.Semaphore(6)
def moment(i,t):
    "A picture of one moment, made from the video the first time."
    p=f'{PICS}/m{i}-{t}.jpg'
    if not os.path.exists(p):
        c=sqlite3.connect('file:data/library.db?mode=ro',uri=True); r=c.execute('select path from scenes where id=?',(i,)).fetchone(); c.close()
        if not r or not r[0]: raise FileNotFoundError
        with MAKING: out=subprocess.run(['ffmpeg','-v','error','-ss',str(t),'-i',os.path.join(CFG['library'],r[0]),'-frames:v','1','-vf','scale=480:-2','-f','image2pipe','-c:v','mjpeg','-q:v','3','-'],capture_output=True,timeout=30,stdin=subprocess.DEVNULL).stdout
        if not out: raise FileNotFoundError
        n=f'{p}.{threading.get_ident()}'; open(n,'wb').write(out); os.replace(n,p)
    return open(p,'rb').read()
CLIPPING=threading.Semaphore(4)
def clip(i,t):
    "Six seconds from one moment, small and silent, made the first time."
    p=f'{PICS}/c{i}-{t}.mp4'
    if not os.path.exists(p):
        c=sqlite3.connect('file:data/library.db?mode=ro',uri=True); r=c.execute('select path from scenes where id=?',(i,)).fetchone(); c.close()
        if not r or not r[0]: raise FileNotFoundError
        n=f'{p}.{threading.get_ident()}'
        with CLIPPING:
            if not os.path.exists(p):
                try:
                    ok=subprocess.run(['ffmpeg','-v','error','-y','-threads','2','-ss',str(t),'-t','6','-i',os.path.join(CFG['library'],r[0]),'-an','-sn','-vf','scale=480:-2,fps=24','-c:v','libx264','-preset','veryfast','-crf','27','-pix_fmt','yuv420p','-threads','2','-movflags','+faststart','-map_metadata','-1','-f','mp4',n],capture_output=True,timeout=30,stdin=subprocess.DEVNULL).returncode==0
                    if not ok or os.path.getsize(n)<2000: raise FileNotFoundError
                    os.replace(n,p)
                finally:
                    if os.path.exists(n): os.remove(n)
    return open(p,'rb').read()
# The prototype's own player, with its types taken out.
PLAYER=subprocess.run(['node','-e',"const t=require('./web/node_modules/typescript');process.stdout.write(t.transpileModule(require('fs').readFileSync('web/src/stream.ts','utf8'),{compilerOptions:{target:'es2022',module:'esnext'}}).outputText)"],capture_output=True,check=True).stdout
def picture(h,w):
    p=f'{PICS}/{h}-{w}.webp'
    if not os.path.exists(p):
        im=ImageOps.exif_transpose(Image.open(f'{BLOBS}/{h[:2]}/{h[2:4]}/{h}')).convert('RGB'); im.thumbnail((w,w*2),Image.LANCZOS,reducing_gap=3); t=f'{p}.{threading.get_ident()}'; im.save(t,'WEBP',quality=82); os.replace(t,p)
    return open(p,'rb').read()
WIDE={'480':480,'960':960,'1440':1440,None:960}
class H(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*a): pass
    def send(self,code,body=b'',type='text/plain; charset=utf-8',**h):
        if not isinstance(body,bytes): body=json.dumps(body).encode(); type='application/json'
        self.send_response(code); self.send_header('content-type',type); self.send_header('content-length',str(len(body)))
        for k,v in h.items(): self.send_header(k.replace('_','-'),v)
        self.end_headers(); self.wfile.write(body)
    def part(self,b,type):
        "A video, or the part of it asked for; some browsers only play when that works."
        m=re.fullmatch(r'bytes=(\d+)-(\d*)',self.headers.get('range') or ''); h={'accept_ranges':'bytes','cache_control':'private, max-age=31536000'}
        if not m or int(m[1])>=len(b): return self.send(200,b,type,**h)
        a=int(m[1]); z=min(int(m[2] or len(b)),len(b)-1); self.send(206,b[a:z+1],type,content_range=f'bytes {a}-{z}/{len(b)}',**h)
    def do_GET(self): self.go(None)
    def do_POST(self): self.go(self.rfile.read(int(self.headers.get('content-length') or 0)))
    def go(self,body):
        u=U.urlsplit(self.path); q=dict(U.parse_qsl(u.query)); p=u.path
        try:
            if q.get('token')==TOKEN and p=='/': return self.send(303,location='/',set_cookie=f'alcova={TOKEN}; HttpOnly; SameSite=Lax; Path=/; Max-Age=31536000')
            if f'alcova={TOKEN}' not in (self.headers.get('cookie') or '').split('; '): return self.send(401,'Open the link with the access code.'.encode())
            if body is not None and p=='/d/markers': return self.send(200,markers(json.loads(body)))
            if p.startswith('/api/v1/'):
                if body and b'"performer"' in body: body=json.dumps(expand(json.loads(body))).encode()
                if body is not None and p not in READ_ONLY: return self.send(403,b'The designs can only read.')
                return self.proxy(body)
            if body is not None: return self.send(405)
            if p=='/d/performers': return self.send(200,{'people':ALL,'tags':TAGS})
            if p=='/d/tags': return self.send(200,TAGLIST)
            if m:=re.fullmatch(r'/d/frame/(\d+)/(\d{1,5})',p): return self.send(200,frame(int(m[1]),int(m[2])),'image/jpeg',cache_control='private, max-age=86400')
            if p=='/stream.js': return self.send(200,PLAYER,'text/javascript',cache_control='no-cache')
            if m:=re.fullmatch(r'/d/scene/(\d+)',p): return self.send(200,scene(int(m[1])))
            if m:=re.fullmatch(r'/d/sprite/(\d+)',p): f=sprite(int(m[1])); return self.send(200,open(f,'rb').read(),'image/jpeg',cache_control='private, max-age=86400') if f else self.send(404)
            if m:=re.fullmatch(r'/d/moment/(\d+)/(\d{1,5})',p): return self.send(200,moment(int(m[1]),int(m[2])),'image/jpeg',cache_control='private, max-age=31536000')
            if m:=re.fullmatch(r'/d/clip/(\d+)/(\d{1,5})',p): return self.part(clip(int(m[1]),int(m[2])),'video/mp4')
            if p=='/d/new': return self.send(200,newest())
            if p=='/d/search': return self.send(200,search(q.get('q','')))
            if p=='/d/addable': return self.send(200,addable(q.get('q','')))
            if m:=re.fullmatch(r'/d/draft/(scene|performer)/(\d+)',p): return self.send(200,draft(m[1],int(m[2]),q)) if (SCENE if m[1]=='scene' else BORN).get(int(m[2])) else self.send(404)
            if p=='/d/find': return self.send(200,find(q.get('q','')))
            if m:=re.fullmatch(r'/d/performer/(\d+)',p): r=performer(int(m[1])); return self.send(200,r) if r else self.send(404)
            if m:=re.fullmatch(r'/d/pic/([0-9a-f]{32})',p): return self.send(200,picture(m[1],WIDE[q.get('w')]),'image/webp',cache_control='private, max-age=31536000, immutable')
            if m:=re.fullmatch(r'/d/cover/(\d+)',p):
                h=COVER.get(int(m[1]))
                if h and os.path.exists(f'{BLOBS}/{h[:2]}/{h[2:4]}/{h}'): return self.send(200,picture(h,WIDE[q.get('w')]),'image/webp',cache_control='private, max-age=31536000, immutable')
                self.path=f'/api/v1/scenes/{m[1]}/thumb'; return self.proxy(None)
            f={'/':'index.html'}.get(p,p[1:])
            if re.fullmatch(r'(index\.html|look\.css|look\.js|player\.js|settings\.js|edit\.js|fonts/[a-z]+\.woff2)',f): return self.send(200,open(f'{HERE}/{f}','rb').read(),TYPES[os.path.splitext(f)[1]],cache_control='no-cache')
            self.send(404)
        except (BrokenPipeError,ConnectionResetError): self.close_connection=True
        except (FileNotFoundError,subprocess.TimeoutExpired): self.send(404)
    def proxy(self,body):
        c=http.client.HTTPConnection('127.0.0.1',APP,timeout=60); h={k:v for k,v in self.headers.items() if k.lower() in('range','content-type','if-none-match')}; h['Authorization']='Bearer '+TOKEN
        try:
            c.request('GET' if body is None else 'POST',self.path,body,h); r=c.getresponse(); n=r.getheader('content-length'); self.send_response(r.status)
            for k,v in r.getheaders():
                if k.lower() in('content-type','content-length','content-range','accept-ranges','cache-control','etag'): self.send_header(k,v)
            if n is None and r.status not in(204,304): self.send_header('connection','close'); self.close_connection=True
            self.end_headers()
            while b:=r.read1(65536): self.wfile.write(b)
        finally: c.close() # so that the server stops converting when the player leaves
ThreadingHTTPServer(('0.0.0.0',PORT),H).serve_forever()
