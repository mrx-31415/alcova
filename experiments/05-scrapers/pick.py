"""Chooses community scrapers that match links in the library."""
import sqlite3,glob,os,random,shutil,json,yaml,collections
random.seed(7); C='community/scrapers'
shutil.rmtree('flat',ignore_errors=True); os.mkdir('flat')
for e in sorted(os.listdir(C)):
    p=f'{C}/{e}'
    if os.path.isdir(p): shutil.copytree(p,f'flat/{e}')
    elif e.endswith('.yml'): os.makedirs(f'flat/{e[:-4]}',exist_ok=True); shutil.copy(p,f'flat/{e[:-4]}/{e}')
pats={'scene':[],'performer':[]}
for f in glob.glob('flat/*/*.yml'):
    try: d=yaml.safe_load(open(f))
    except Exception: continue
    if not isinstance(d,dict): continue
    dr=d.get('driver') or {}
    for k in pats:
        for x in d.get(k+'ByURL') or []:
            for u in x.get('url') or []: pats[k].append((u,f.split('/')[1],x['action'],bool(dr.get('useCDP')),bool(dr.get('useSurf'))))
c=sqlite3.connect('file:../stash-source.sqlite?mode=ro&immutable=1',uri=True); picks=[]
for kind,n in (('scene',70),('performer',30)):
    by=collections.defaultdict(list)
    for (u,) in c.execute(f'select url from {kind}_urls'):
        m={p[1:] for p in pats[kind] if p[0] in u}
        if len({x[0] for x in m})==1 and not any(x[2] for x in m): by[sorted(m)[0]].append(u)
    print(kind,'scrapers to choose from',len(by))
    top=sorted(by,key=lambda k:-len(by[k]))[:n//2]; rest=random.sample([k for k in by if k not in top],min(n-n//2,len(by)-len(top)))
    for k in top+rest: picks.append(dict(kind=kind,scraper=k[0],action=k[1],surf=k[3],links=len(by[k]),url=random.choice(by[k])))
json.dump(picks,open('picks.json','w'),indent=1); print(len(picks),collections.Counter((p['kind'],p['action']) for p in picks),'surf',sum(p['surf'] for p in picks))
