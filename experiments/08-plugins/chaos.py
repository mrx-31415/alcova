"""Eleven kinds of misbehaviour, with the grid's response time measured throughout."""
import json,subprocess,time,urllib.request,threading,statistics as st,os,sys
P=8595; D='data/plug'
srv=subprocess.Popen(['target/release/alcova-prototype','--data',D,'serve','--listen',f'127.0.0.1:{P}'],stdout=subprocess.PIPE,stderr=open(D+'/srv.log','w'),text=True); srv.stdout.readline(); T=open(D+'/token').read().strip()
def rq(p,b=None,t=60):
    r=urllib.request.Request(f'http://127.0.0.1:{P}/api/v1{p}',None if b is None else json.dumps(b).encode(),{'authorization':'Bearer '+T,'content-type':'application/json'})
    try:
        with urllib.request.urlopen(r,timeout=t) as x: d=x.read(); return json.loads(d) if d[:1] in b'{[n"' and d else d
    except urllib.error.HTTPError as e: return {'http':e.code,**json.loads(e.read())}
got=[]
def listen():
    r=urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{P}/api/v1/events',headers={'authorization':'Bearer '+T}))
    for l in r:
        if l.startswith(b'data:'):
            m=json.loads(l[5:]); 
            if m['type']=='badges': got.append((time.perf_counter(),m['scenes']))
threading.Thread(target=listen,daemon=True).start()
rss=lambda pid:int(open(f'/proc/{pid}/statm').read().split()[1])*4//1024
def kids(): return [int(x) for x in subprocess.run(['pgrep','-P',str(srv.pid)],capture_output=True,text=True).stdout.split()]
def grid(n,secs=0):
    v=[];b=[]; e=time.time()+secs; i=0
    while i<n or time.time()<e:
        t=time.perf_counter(); r=rq('/scenes/query',{'offset':(i*60)%20000,'limit':60,'sort':'created_at','desc':True}); v.append((time.perf_counter()-t)*1000)
        t=time.perf_counter(); rq('/badges',[x['id'] for x in r['items']]); b.append((time.perf_counter()-t)*1000); i+=1; time.sleep(.02)
    v.sort(); return f"grid median {st.median(v):.1f} worst {v[-1]:.0f} ms, badge request worst {max(b):.0f} ms ({i} pages)"
try:
    print('no plugins:      ',grid(100)); print('server',rss(srv.pid),'MB')
    
    for p in ('badges','quick-rate'): rq('/plugins/'+p,{'enabled':True})
    time.sleep(1); ids=[x['id'] for x in rq('/scenes/query',{'offset':0,'limit':60,'sort':'created_at','desc':True})['items']]
    got.clear(); t=time.perf_counter(); rq('/badges',ids); time.sleep(.6); print('badges for 60 scenes arrive after',[round((a-t)*1000) for a,_ in got],'ms, scenes with any:',sum(len(b) for _,b in got)); t=time.perf_counter(); k=rq('/badges',ids); print('second time, at once:',len(k),'scenes,',round((time.perf_counter()-t)*1000,1),'ms')
    print('good plugin:     ',grid(100))
    a=rq('/plugins/quick-rate/actions/rate',{'scene':ids[0]}); print('asks for',[f['key'] for f in a['form']]); a=rq('/plugins/quick-rate/actions/rate',{'scene':ids[0],'form':{'picture':5,'story':5,'again':True}}); print(a['message'],'->',rq(f'/scenes/{ids[0]}')['rating'])
    print('bad settings refused:',rq('/plugins/quick-rate',{'settings':{'strict':'evil'}}))
    for m in ("slow","hang","crash","crash at start","nonsense","flood","endless line","wrong badges","memory","busy","other scenes"):
        rq('/plugins/chaos',{'enabled':True,'settings':{'mode':m}}); time.sleep(.8); got.clear(); t=time.perf_counter(); g=grid(60,8)
        mine=[b['chaos'] for _,x in got for b in x.values() if 'chaos' in b]; t=time.perf_counter(); ok=rq('/plugins/quick-rate/actions/rate',{'scene':ids[1]}); other=(time.perf_counter()-t)*1000
        a=rq('/plugins/chaos/actions/poke',{'scene':ids[2]}) if m not in('hang','busy') else {'message':'(not tried)'}
        p=[x for x in rq('/plugins')['plugins'] if x['id']=='chaos'][0]
        print(f"{m:15} {g} | other plugin {other:.0f} ms {'ok' if ok.get('form') else ok} | server {rss(srv.pid)} MB | restarts {p['restarts']} | says: {p['trouble']} | poke: {a.get('error') or a.get('message')}",flush=True)
        if m=='wrong badges': print('   shown:',mine[:1])
    rq('/plugins/chaos',{'enabled':False}); time.sleep(.5)
    print('plugin processes left:',len([1 for x in subprocess.run(['pgrep','-af','main.py'],capture_output=True,text=True).stdout.splitlines() if 'chaos' in os.readlink(f"/proc/{x.split()[0]}/cwd")]))
    print('after:           ',grid(100))
finally: srv.terminate(); srv.wait(); time.sleep(.5); print('left after the server stopped:',subprocess.run(['pgrep','-cf','python3 main.py'],capture_output=True,text=True).stdout.strip())
