"""The same against Stash v0.32.1, with the exact requests its own UI sends."""
import sys,os,re,glob,json,time,urllib.request,statistics as st,subprocess
os.environ.setdefault('DATA','data/bulk'); os.environ.setdefault('PORT','8592'); sys.path.insert(0,'experiments'); from t import call
G=os.path.expanduser('~/tools/stash')
src={f:subprocess.run(['git','-C',G,'show','v0.32.1:'+f],capture_output=True,text=True).stdout for f in subprocess.run(['git','-C',G,'ls-tree','-r','--name-only','v0.32.1','ui/v2.5/graphql'],capture_output=True,text=True).stdout.split()}
frag={}
for s in src.values():
    for m in re.finditer(r'^fragment (\w+) on .*?^}',s,re.S|re.M): frag[m[1]]=m[0]
def full(q):
    need,todo=set(),[q]
    while todo:
        for n in re.findall(r'\.\.\.(\w+)',todo.pop()):
            if n not in need and n!='on': need.add(n); todo.append(frag[n])
    return q+'\n'+'\n'.join(frag[n] for n in sorted(need))
def gq(q,v):
    r=urllib.request.Request('http://localhost:19998/graphql',json.dumps({'query':q,'variables':v}).encode(),{'content-type':'application/json'}); t=time.perf_counter()
    raw=urllib.request.urlopen(r,timeout=900).read(); ms=(time.perf_counter()-t)*1000; d=json.loads(raw)
    if d.get('errors'): raise SystemExit(str(d['errors'])[:400])
    return d['data'],ms,len(raw)
op=lambda name:next(m[0] for s in src.values() for m in re.finditer(r'^(query|mutation) %s\b.*?^}'%name,s,re.S|re.M))
find,bulk=full(op('FindScenes')),full(op('BulkSceneUpdate')); slim='mutation($input:BulkSceneUpdateInput!){bulkSceneUpdate(input:$input){id}}'
print('LISTING, newest first')
F=lambda p,n:{'filter':{'page':p,'per_page':n,'sort':'created_at','direction':'DESC'},'scene_filter':{}}
gq(find,F(1,40))
for n in (40,1000):
    r=[gq(find,F(p,n)) for p in (1,2,3)]; print(f'  Stash {n:5} scenes: median {st.median(x[1] for x in r):6.0f} ms, {r[0][2]/1e6:.2f} MB')
t=[gq(find,F(p,1000)) for p in range(1,11)]; print(f'  Stash 10,000 scenes, ten pages of 1,000: {sum(x[1] for x in t):.0f} ms')
Q={'sort':'created_at','desc':True}; lim=500
for n in (60,500):
    r=[call('/scenes/query',{**Q,'offset':o*n,'limit':n}) for o in range(1,4)]; print(f'  ours  {n:5} scenes: median {st.median(x[1] for x in r):6.1f} ms, {len(json.dumps(r[0][0]))/1e6:.2f} MB')
o=[call('/scenes/query',{**Q,'offset':k*500,'limit':500}) for k in range(20)]; print(f'  ours  10,000 scenes, twenty pages of 500: {sum(x[1] for x in o):.0f} ms')
ids=[int(s['id']) for x in t for s in x[0]['findScenes']['scenes']]; mine=[i['id'] for x in o for i in x[0]['items']]; print('  same scenes:',len(set(ids)&set(mine)),'of',len(set(ids)))
f=call('/scenes/facets',{'limit':5000})[0]; tag=f['tags'][-1]['id']; perf=f['performers'][-1]['id']
have=lambda k,v:gq('query($f:SceneFilterType){findScenes(scene_filter:$f,filter:{per_page:0}){count}}',{'f':{k:{'value':[str(v)],'modifier':'INCLUDES'}}})[0]['findScenes']['count']
for label,doc,n in (('ids only in reply',slim,10000),('as its UI asks',bulk,10000)):
    for what,field,v in (('tag','tag_ids',tag),('performer','performer_ids',perf)):
        for mode in ('ADD','REMOVE'):
            d,ms,size=gq(doc,{'input':{'ids':[str(i) for i in ids[:n]],field:{'ids':[str(v)],'mode':mode}}})
            print(f'  Stash {mode.lower():6} {what:9} {n:6} scenes, {label}: {ms/1000:6.2f} s, {size/1e6:5.1f} MB; scenes with it now {have("tags" if what=="tag" else "performers",v)}',flush=True)
