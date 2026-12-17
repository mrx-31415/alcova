"""Chooses name searches and pages that need a browser."""
import json,sqlite3,yaml,glob,random,collections,re
random.seed(11); c=sqlite3.connect('file:../stash-source.sqlite?mode=ro&immutable=1',uri=True)
top=c.execute('select p.name from performers p join performers_scenes ps on ps.performer_id=p.id group by p.id order by count(*) desc limit 1').fetchone()[0]
by=collections.defaultdict(list); cdp=[]; urls={k:[u for (u,) in c.execute(f'select url from {k}_urls')] for k in('scene','performer')}
for f in glob.glob('flat/*/*.yml'):
    try: d=yaml.safe_load(open(f))
    except Exception: continue
    if not isinstance(d,dict): continue
    dr=d.get('driver') or {}; sc=f.split('/')[1]; txt=open(f).read()
    x=d.get('performerByName')
    if x and not dr.get('useCDP') and 'localhost' not in txt: by[x['action']].append((sc,f.split('/')[2][:-4]))
    if dr.get('useCDP'):
        for k in urls:
            for x in d.get(k+'ByURL') or []:
                m=[u for u in urls[k] if any(p in u for p in x['url'])]
                if m: cdp.append(dict(kind=k,scraper=sc,action=x['action'],url=random.choice(m)))
P=[dict(kind='performer',scraper=s,file=i,action=a,name=top) for a,l in by.items() for s,i in random.sample(sorted(l),min(len(l),{'script':6,'scrapeXPath':9,'scrapeJson':4}[a]))]
json.dump(P,open('picks3.json','w')); json.dump(cdp,open('picks4.json','w')); print(len(P),'name searches',len(cdp),'browser pages',sorted({p['scraper'] for p in cdp}))
s=open('cmp.py').read()
s=s.replace("def stash(p):\n    r=urllib.request.Request(f'http://{IP}:9999/graphql',json.dumps({'query':Q[p['kind']],'variables':{'u':p['url']}})","NQ='query($s:ID!,$q:String!){r:scrapeSinglePerformer(source:{scraper_id:$s},input:{query:$q}){name disambiguation gender urls birthdate images}}'\ndef stash(p):\n    r=urllib.request.Request(f'http://{IP}:9999/graphql',json.dumps({'query':NQ,'variables':{'s':p['file'],'q':p['name']}} if 'name' in p else {'query':Q[p['kind']],'variables':{'u':p['url']}})")
s=s.replace("'url':p['url']})+","**{k:p[k] for k in('url','name','file') if k in p}})+").replace("def pic(v): return","def pic(v): return isinstance(v,dict) and").replace("OLD={r['url']","OLD={r.get('url')").replace("p['url'])\n    pass","p.get('url'))\n    pass").replace("OLD.get(p['url'])","None").replace("'alcova-scraperd','-parallel','6'","'alcova-scraperd','-parallel','6','-cdp',sys.argv[3] if len(sys.argv)>3 else ''")
open('cmp.py','w').write(s)
