"""Times the kinds of filter people use, first time and from the cache."""
import sys;sys.path.insert(0,'experiments');from t import call
import sqlite3
c=sqlite3.connect('file:'+__import__('os').environ.get('DATA','data/big')+'/library.db?mode=ro',uri=True)
tags=[r[0] for r in c.execute('select tag_id from scene_tags group by 1 order by count(*) desc limit 12')]
perf=c.execute('select performer_id from scene_performers group by 1 order by count(*) desc').fetchone()[0]
F=lambda f,op,v,**k:dict(field=f,op=op,value=v,**k)
qs={'everything':{}, 'by title':{'sort':'title'}, 'random':{'sort':'random','seed':5},
'top tag':{'filter':F('tags','any',[tags[0]],children=True)}, 'six common tags, all':{'filter':F('tags','all',tags[:6])},
'tag, not tag, rating':{'filter':{'all':[F('tags','any',[tags[1]],children=True),{'not':F('tags','any',[tags[5]],children=True)},F('duration','gte',1200)]},'sort':'duration','desc':True},
'performer':{'filter':F('performers','any',[perf])},'search "the"':{'q':'the'},'path contains':{'filter':F('path','contains','a')}}
for n,q in qs.items():
    r,ms=call('/scenes/query',{**q,'limit':60}); r2,ms2=call('/scenes/query',{**q,'limit':60,'offset':max(0,r['total']-60)})
    print(f"{n:24}{r['total']:7} first {ms:6.1f} ms   jump to end {ms2:5.1f} ms (cached={r2['cached']})")
