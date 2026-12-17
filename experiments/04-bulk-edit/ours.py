"""Tag and performer edits on 10,000 scenes."""
import sys,os,statistics as st; os.environ.setdefault('DATA','data/bulk'); sys.path.insert(0,'experiments'); from t import call
f=call('/scenes/facets',{'limit':5000})[0]; tag=f['tags'][-1]['id']; perf=f['performers'][-1]['id']
def ids(n): return call_ids[:n]
Q={'sort':'random','seed':5}
call_ids=[]
for o in range(0,10000,500): call_ids+= [i['id'] for i in call('/scenes/query',{**Q,'offset':o,'limit':500})[0]['items']]
ids=call_ids[:10000]; print(len(set(ids)),'scenes')
for name,k in (('add a tag','add_tags'),('remove a tag','remove_tags'),('add a performer','add_performers'),('remove a performer','remove_performers')):
    v=tag if 'tag' in k else perf; inv=k.replace('add','X').replace('remove','add').replace('X','remove'); out=[]
    for _ in range(5):
        if k.startswith('remove'): call('/scenes/edit',{'ids':ids,inv:[v]})
        r,ms=call('/scenes/edit',{'ids':ids,k:[v]}); out.append((ms,r['save_ms'],r['index_ms'],len(r['changed'])))
        if k.startswith('add'): call('/scenes/edit',{'ids':ids,inv:[v]})
    print(f'{name:20} total %4.0f ms (saved %4.0f, index %4.0f), worst %4.0f, changed %d'%(*[st.median(x) for x in list(zip(*out))[:3]],max(o[0] for o in out),out[-1][3]))
