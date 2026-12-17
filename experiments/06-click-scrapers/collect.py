"""Saves a few pages per site for offline tests. Stops at the first refusal."""
import sys,sqlite3,random,json,time,re,os
from concurrent.futures import ThreadPoolExecutor
from playwright.sync_api import sync_playwright
random.seed(4); c=sqlite3.connect('file:data/stash-source.sqlite?mode=ro&immutable=1',uri=True)
SITES=sys.argv[1:] # host names
jobs={}
for h in SITES:
    rows=c.execute('select distinct s.id,u.url,s.title,s.date,(select name from studios where id=s.studio_id) from scene_urls u join scenes s on s.id=u.scene_id where u.url like ? and s.title<>"" and s.date is not null and exists(select 1 from performers_scenes p where p.scene_id=s.id)',(f'https://{h}/%',)).fetchall()
    jobs[h]=[dict(url=u,title=t,date=d,studio=st,performers=[x[0] for x in c.execute('select name from performers p join performers_scenes s on s.performer_id=p.id where scene_id=?',(i,))]) for i,u,t,d,st in random.sample(rows,min(12,len(rows)))]
def site(h):
    out=[]
    with sync_playwright() as p:
        b=p.chromium.launch(executable_path=os.path.expanduser('~/.cache/ms-playwright/chromium-1234/chrome-linux64/chrome'),headless=True); x=b.new_context(viewport={'width':1400,'height':1000}); g=x.new_page()
        for n,j in enumerate(jobs[h]):
            try:
                r=g.goto(j['url'],timeout=40000,wait_until='domcontentloaded'); 
                try: g.wait_for_load_state('networkidle',timeout=8000)
                except Exception: pass
                html=g.content(); j.update(status=r.status,final=g.url,file=f'{h}-{n}.html',size=len(html),heading=(g.title() or '')[:60])
                open('data/picker/pages/'+j['file'],'w').write(html)
                if n==0: g.add_style_tag(content='img,video,picture{filter:blur(24px)!important}'); g.screenshot(path=f'data/picker/{h}.png')
            except Exception as e: j['error']=str(e)[:100]
            out.append(j)
            if j.get('status') in (403,429,503) or 'just a moment' in j.get('heading','').lower(): print(h,'refused; stopping there'); break
            time.sleep(4)
        b.close()
    return h,out
with ThreadPoolExecutor(6) as ex: R=dict(ex.map(site,SITES))
json.dump(R,open('data/picker/pages.json','w'),indent=1)
n=lambda s:re.sub(r'[^a-z0-9]','',s.lower())
for h,l in R.items():
    print(h,len(l),'pages')
    for j in l: t=n(open('data/picker/pages/'+j['file']).read()) if 'file' in j else ''; print('  ',j.get('status'),j.get('size'),j.get('error',''),'moved' if j.get('final','').rstrip('/')!=j['url'].rstrip('/') else '','title in page',n(j['title']) in t,'| performers',sum(n(p) in t for p in j['performers']),'/',len(j['performers']))
