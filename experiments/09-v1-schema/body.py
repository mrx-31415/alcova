"""Works out height, breast, butt and shape groups from measurements, and shows how they divide a real library."""
import sqlite3,re,collections,sys
# Cup steps, about an inch each. Letters that only British sizes have are read as British, the rest as American.
CUP={'AA':0,'A':1,'B':2,'C':3,'D':4,'DD':5,'E':5,'EE':6,'DDD':6,'F':6,'G':7,'H':8,'FF':8,'I':9,'J':10,'GG':10,'K':11,'L':12,'HH':12,'M':13,'JJ':14}
def size(m):
    g=re.match(r'^\s*(\d{2,3})\s*([A-Za-z]{0,4})\s*(?:-\s*(\d{2,3})\s*-\s*(\d{2,3}))?\s*$',m or ''); return (int(g[1]),CUP.get(g[2].upper()),g[3] and int(g[3]),g[4] and int(g[4])) if g else (None,)*4
def group(v,names,limits): return None if v is None else names[sum(v>=x for x in limits)]
def body(height,measurements):
    band,cup,waist,hips=size(measurements); bust=band+cup if band and cup is not None else None
    # A wider band with the same letter holds more: 36C is as large as 34D.
    volume=cup+(band-34)/2 if bust else None
    shape=None
    if bust and waist and hips: shape='Straight' if min(bust,hips)-waist<7 else 'Top-heavy' if bust-hips>=4 else 'Pear' if hips-bust>=2 else 'Hourglass'
    return {'height':group(height,['Petite','Average','Tall'],[158,170]),'breasts':group(volume,['Small','Medium','Large','Very large'],[2,4,6]),'butt':group(hips,['Small','Medium','Large','Very large'],[34,36,39]),'shape':shape}
if __name__=='__main__':
    c=sqlite3.connect('file:%s?mode=ro'%(sys.argv[1] if len(sys.argv)>1 else 'data/stash-source.sqlite'),uri=True); n=collections.defaultdict(collections.Counter); tags=collections.defaultdict(collections.Counter)
    for i,h,m in c.execute("select id,height,measurements from performers where gender is null or gender<>'MALE'").fetchall():
        b=body(h,m)
        for k,v in b.items(): n[k][v]+=1
        for (t,) in c.execute("select t.name from performers_tags x join tags t on t.id=x.tag_id where performer_id=? and t.name glob 'B*Shape.*'",(i,)): tags[t][b['shape']]+=1
    for k,v in n.items(): print(k,dict(v.most_common()))
    for k,v in tags.items(): print('  plugin said',k,dict(v.most_common()))
