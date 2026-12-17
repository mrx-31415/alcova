"""Runs each link through Stash and through the isolated helper and compares."""
import json,subprocess,threading,time,urllib.request,hashlib,queue,sys
from concurrent.futures import ThreadPoolExecutor
IP=open('ip').read().strip(); picks=json.load(open(sys.argv[1] if len(sys.argv)>1 else 'picks.json'))
Q={'scene':'mutation' and 'query($u:String!){r:scrapeSceneURL(url:$u){title code details director urls date image studio{name urls image} tags{name} performers{name gender urls birthdate image} duration}}',
 'performer':'query($u:String!){r:scrapePerformerURL(url:$u){name disambiguation gender urls birthdate ethnicity country eye_color height measurements fake_tits career_start career_end tattoos piercings aliases tags{name} images details death_date hair_color weight}}'}
NQ='query($s:ID!,$q:String!){r:scrapeSinglePerformer(source:{scraper_id:$s},input:{query:$q}){name disambiguation gender urls birthdate images}}'
def stash(p):
    r=urllib.request.Request(f'http://{IP}:9999/graphql',json.dumps({'query':NQ,'variables':{'s':p['file'],'q':p['name']}} if 'name' in p else {'query':Q[p['kind']],'variables':{'u':p['url']}}).encode(),{'content-type':'application/json'}); t=time.time()
    try: d=json.loads(urllib.request.build_opener(urllib.request.ProxyHandler({})).open(r,timeout=150).read())
    except Exception as e: return None,repr(e),time.time()-t
    return (d.get('data') or {}).get('r'),'; '.join(e['message'] for e in d.get('errors') or []),time.time()-t
P=subprocess.Popen('docker run --rm -i --name snx-box --network snx-box --read-only --tmpfs /tmp:size=64m --cap-drop ALL --security-opt no-new-privileges --pids-limit 256 --memory 1g --memory-swap 1g -e HTTP_PROXY=http://snx-egress:3128 -e HTTPS_PROXY=http://snx-egress:3128 -e NO_PROXY=172.23.0.2 -v'.split()+[__import__('os').getcwd()+'/box:/scrapers','alcova-scraperd','-parallel','6','-cdp',sys.argv[3] if len(sys.argv)>3 else ''],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=open('box.err','w'),text=True)
wait={}
def reader():
    for l in P.stdout: a=json.loads(l); wait[a['id']].put(a)
threading.Thread(target=reader,daemon=True).start(); lock=threading.Lock()
def ours(i,p):
    wait[i]=queue.Queue()
    with lock: P.stdin.write(json.dumps({'id':i,'scraper':p['scraper'],'type':p['kind'].upper(),**{k:p[k] for k in('url','name','file') if k in p}})+'\n'); P.stdin.flush()
    try: a=wait[i].get(timeout=150)
    except queue.Empty: return None,'no answer',150
    return a.get('result'),a.get('error',''),a['ms']/1000
def empty(v): return v in (None,'',[],{})
def norm(v,k=''):
    if isinstance(v,dict): return {a:n for a,b in v.items() if a not in('stored_id','url','remote_site_id','movies','groups','parent','__typename','fingerprints','remote_deleted','remote_merged_into_id','alias_list','career_length','twitter','instagram','image','images') and not empty(n:=norm(b,a))}
    if isinstance(v,list): return sorted((norm(x) for x in v),key=lambda x:json.dumps(x,sort_keys=True))
    return v
def only(b,a):
    if isinstance(a,dict) and isinstance(b,dict): return {k:only(b[k],a[k]) for k in a if k in b}
    if isinstance(a,list) and isinstance(b,list) and a: return [only(x,a[0]) for x in b]
    return b
def pic(v): return isinstance(v,dict) and bool(v and (v.get('image') or v.get('images')))
OLD={r.get('url'):r for r in json.load(open('result.json'))}
def one(ip):
    i,p=ip; old=OLD.get(p.get('url'))
    pass
    s=tuple(old['stash']) if old else stash(p); o=ours(i,p); a,b=norm(s[0]),norm(only(o[0],s[0]) if s[0] else o[0]); diff=[]
    if not empty(a) and not empty(b): diff=([] if a==b else ['list']) if isinstance(a,list) else [k for k in set(a)|set(b) if a.get(k)!=b.get(k)]+(['image'] if pic(s[0])!=pic(o[0]) else [])
    kind='both empty' if empty(a) and empty(b) else 'only Stash' if empty(b) else 'only ours' if empty(a) else 'different' if diff else 'same'
    return dict(p,verdict=kind,diff=diff,stash=s,ours=o)
with ThreadPoolExecutor(6) as ex: R=list(ex.map(one,enumerate(picks)))
P.stdin.close(); P.wait(20); json.dump(R,open(sys.argv[2],'w'),indent=1)
import collections,statistics as st
print(collections.Counter(r['verdict'] for r in R))
for a in ('scrapeXPath','scrapeJson','script'): print(a,collections.Counter(r['verdict'] for r in R if r['action']==a),'median s: Stash %.1f ours %.1f'%tuple(st.median([r[w][2] for r in R if r['action']==a and r['verdict']=='same'] or [0]) for w in('stash','ours')))
for r in R:
    if r['verdict'] not in('same',): print(f"{r['verdict']:11} {r['kind']:9} {r['scraper'][:24]:24} {r['action']:11} {r['diff']} | {r['stash'][1][:90]} | {r['ours'][1][:90]}")
