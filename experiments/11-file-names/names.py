"""How often does a file name alone lead to the right scene? Asks the library about itself: every scene with a studio,
date and performers is an answer, every file name a question. Only reads, and sends nothing anywhere.
Prints counts only. Run from the repository: python3 experiments/11-file-names/names.py"""
import sqlite3,re,os,unicodedata,collections
def ro(p): return sqlite3.connect(f'file:{p}?mode=ro',uri=True)
def words(s): return re.findall(r'[a-z0-9]+',unicodedata.normalize('NFKD',(s or '').lower().replace("'",'').replace('’','')).encode('ascii','ignore').decode())
glue=lambda s:''.join(words(s))
def dates(n):
    out=set()
    for a,b,c in re.findall(r'(?<!\d)((?:19|20)?\d\d)[ ._-](\d\d)[ ._-](\d\d)(?!\d)',n):
        for y,m,d in ((a,b,c),)+(((c,b,a),) if len(a)==2 else ()): # year first, or day first
            if 1<=int(m)<=12 and 1<=int(d)<=31: out.add(f'{y if len(y)==4 else "20"+y}-{m}-{d}')
    return out
FILLER=set('the a an and of to in on with for my her his is at it you i me xxx mp4 1080p 720p 2160p 4k'.split())
def main():
    d=ro('data/stash-source.sqlite'); names={i:os.path.splitext(os.path.basename(p))[0] for i,p in ro('data/library.db').execute('select id,path from scenes') if p}
    cast=collections.defaultdict(list); parent=dict(d.execute('select id,parent_id from studios')); studio=dict(d.execute('select id,name from studios'))
    for s,n in d.execute('select scene_id,p.name from performers_scenes join performers p on p.id=performer_id'): cast[s].append(n)
    S={}; day=collections.defaultdict(list); person=collections.defaultdict(set)
    for i,t,dt,st in d.execute('select id,title,date,studio_id from scenes'):
        S[i]={'title':[w for w in words(t) if w not in FILLER],'date':(dt or '')[:10],'studio':[glue(studio[x]) for x in (st,parent.get(st)) if x and len(glue(studio[x]))>2],'cast':[glue(n) for n in cast[i] if len(words(n))>1]}
        if dt: day[dt[:10]].append(i)
        for n in S[i]['cast']: person[n].add(i)
    facts=lambda n,g,ws,ds,x:{'studio':any(s in g for s in x['studio']),'date':x['date'] in ds,'person':any(p in g for p in x['cast']),'title':len(x['title'])>=2 and sum(w in ws for w in x['title'])>=.8*len(x['title'])}
    dur=dict(d.execute('select x.scene_id,v.duration from scenes_files x join video_files v on v.file_id=x.file_id where x."primary"')); near=lambda a,b:abs((dur.get(a) or 0)-(dur.get(b) or 1e9))<=5
    link=collections.defaultdict(set)
    for s,e,x in d.execute('select scene_id,endpoint,stash_id from scene_stash_ids'): link[s].add((e,x))
    added=sorted(names.keys()&S.keys(),key=dict(d.execute('select id,created_at from scenes')).get)
    rules={'studio + date':lambda f:f['studio'] and f['date'],'studio + date + performer or title':lambda f:f['studio'] and f['date'] and (f['person'] or f['title']),
        'studio + performer + title':lambda f:f['studio'] and f['person'] and f['title'],'date + performer + title':lambda f:f['date'] and f['person'] and f['title'],'performer + title':lambda f:f['person'] and f['title']}
    q=[i for i in S if i in names and S[i]['date'] and S[i]['studio'] and S[i]['cast']]; res={r:collections.Counter() for r in rules}; newest=set(added[-1000:])
    byword=collections.defaultdict(set)
    for p in person: byword[p[:5]].add(p)
    for i in q:
        n=names[i]; g=glue(n); ws=set(words(n)); ds=dates(n); c={s for x in ds for s in day.get(x,())}
        for k in range(len(g)-4):
            for p in byword.get(g[k:k+5],()):
                if g.startswith(p,k): c|=person[p]
        f={s:facts(n,g,ws,ds,S[s]) for s in c}
        for r,fits in rules.items():
            hit={s for s in f if fits(f[s])}; long={s for s in hit if s==i or near(s,i)}
            for k,h in (('',hit),('+',long)):
                # Two entries for the same scene at a service are one answer.
                same=all(s==i or link[s]&link[i] for s in h); what='none' if not h else 'right' if same and i in h else 'several' if len(h)>1 else 'wrong'
                res[r][k+what]+=1; i in newest and res[r].update({k+'new '+what:1})
    print(len(q),'file names,',len(newest&set(q)),'of them among the last 1,000 added'); print(f"{'':36}| all: right  wrong several | and same length: right wrong several | last added, same length: right wrong several none")
    for r,c in res.items(): print(f"{r:36}|{c['right']:11}{c['wrong']:7}{c['several']:8} |{c['+right']:23}{c['+wrong']:6}{c['+several']:8} |{c['+new right']:31}{c['+new wrong']:6}{c['+new several']:8}{c['+new none']:5}")
if __name__=='__main__': main()
