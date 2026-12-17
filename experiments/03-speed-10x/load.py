"""Several people filtering while 5,000-scene edits never stop."""
import sys,threading,time,random;sys.path.insert(0,'experiments');from t import call
def best(n,f): print(f'{n:58}',' '.join(f'{f():6.1f}' for _ in range(3)),'ms')
Q=lambda **k:dict(filter={'all':[dict(field='duration',op='gte',value=1200)]},**k)
best('every tag, performer and studio with counts',lambda:call('/scenes/facets',{'limit':5000})[1])
best('live counts within a large filtered result',lambda:call('/scenes/facets',Q())[1])
for t in ('a','an','blonde'): best('suggest "%s"'%t,lambda:call('/suggest?q='+t)[1])
f=call('/scenes/facets',{'limit':5000})[0]; rare=f['tags'][-1]['id']; big=f['tags'][0]['id']
ids=[i['id'] for o in range(0,240000,24000) for i in call('/scenes/query',{'sort':'random','seed':3,'offset':o,'limit':500})[0]['items']]
print('edit',len(ids),'scenes: add tag %.0f ms, remove it %.0f ms, rating %.0f ms, undo rating %.0f ms'%(call('/scenes/edit',{'ids':ids,'add_tags':[rare]})[1],call('/scenes/edit',{'ids':ids,'remove_tags':[rare]})[1],call('/scenes/edit',{'ids':ids,'set':{'organized':True}})[1],call('/scenes/edit',{'ids':ids,'set':{'organized':False}})[1]))
print('edit one scene %.1f ms'%call('/scenes/edit',{'ids':ids[:1],'set':{'organized':True}})[1])
best('filter right after an edit',lambda:(call('/scenes/edit',{'ids':ids[:1],'set':{'organized':random.random()<.5}}),call('/scenes/query',Q(sort='title')))[1][1])
stop=False; lat=[]; edits=0
def reader(k):
    r=random.Random(k)
    while not stop:
        b=r.choice([Q(sort=r.choice(['title','duration','date'])),{'filter':dict(field='tags',op='any',value=[r.choice(f['tags'][:300])['id']],children=True)},{'q':r.choice(['the','blonde','scene'])}])
        lat.append(call('/scenes/query',{**b,'limit':60})[1]); time.sleep(.05)
T=[threading.Thread(target=reader,args=(k,)) for k in range(4)]; [t.start() for t in T]
e=time.time()+10
while time.time()<e: call('/scenes/edit',{'ids':ids,('add_tags' if edits%2==0 else 'remove_tags'):[rare]}); edits+=1
stop=True; [t.join() for t in T]; lat.sort(); n=len(lat)
print(f'4 people filtering during {edits} back-to-back 5,000-scene edits: median {lat[n//2]:.0f} ms, 95% {lat[n*95//100]:.0f} ms, worst {lat[-1]:.0f} ms ({n} queries)')
