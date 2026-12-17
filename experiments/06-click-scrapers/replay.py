"""Learns from one saved page, reads all the others, and repeats with each page as the example."""
import os
import json,re,sys,glob,collections
from playwright.sync_api import sync_playwright
E=glob.glob(os.path.expanduser('~/.cache/ms-playwright/chromium-1234/chrome-linux*/chrome'))[0]
n=lambda s:re.sub(r'[^a-z0-9]','',(s or '').lower())
PICK=r"""(t)=>{const n=s=>(s||'').toLowerCase().replace(/[^a-z0-9]/g,''), vis=e=>e.checkVisibility()&&!e.closest('script,style,nav,head,option');
 const els=[...document.body.querySelectorAll('*')].filter(vis);
 // What a person would click: the smallest element that shows the value, headings first for a title.
 const smallest=(want,ok=()=>true)=>els.filter(e=>n(SN.textOf(e)).includes(n(want))&&ok(e)).sort((a,b)=>SN.textOf(a).length-SN.textOf(b).length||(b.contains(a)?-1:1))[0];
 const r={};
 const h=els.filter(e=>/^h[1-3]$/.test(e.localName)&&n(SN.textOf(e)).includes(n(t.title)))[0]; r.title=h||smallest(t.title);
 r.date=els.filter(e=>{const x=SN.textOf(e);return x.length<80&&[SN.date(x,'dmy'),SN.date(x,'mdy')].includes(t.date)}).sort((a,b)=>SN.textOf(a).length-SN.textOf(b).length)[0];
 r.performers=t.performers.map(p=>els.find(e=>e.localName==='a'&&n(SN.textOf(e))===n(p))||smallest(p,e=>n(SN.textOf(e))===n(p))).filter(Boolean); if(r.performers[0])r.performers=SN.alike(r.performers[0]);
 const order=r.date&&(SN.date(SN.textOf(r.date),'dmy')===t.date?'dmy':'mdy');
 const full=r.title&&SN.textOf(r.title), at=full?full.toLowerCase().indexOf(t.title.toLowerCase()):-1;
 return {r,order,value:at>=0?full.slice(at,at+t.title.length):undefined}}"""
LEARN="(t)=>{const {r,order,value}=("+PICK+")(t), f={}; if(r.title)f.title=SN.learn(document,'title',[r.title],{value}); if(r.date)f.date=SN.learn(document,'date',[r.date],{order}); if(r.performers.length)f.performers=SN.learn(document,'performers',r.performers); f.image=undefined; delete f.image; return {fields:f}}"
REFINE="([t,R])=>{const {r,order,value}=("+PICK+")(t), f={...R.fields}; const go=(k,els,fix)=>{if(els.length&&f[k])f[k]=SN.refine(document,k,f[k],els,fix)}; if(r.title)go('title',[r.title],{value}); if(r.date)go('date',[r.date],{order}); go('performers',r.performers); return {fields:f}}"
P=json.load(open('data/picker/pages.json'))
def judge(v,j,text):
    out={}
    for k in('title','date'):
        x=v.get(k); on=(n(j['title']) in text) if k=='title' else j['dateon']
        out[k]='n/a' if not on else 'right' if x and (n(x)==n(j['title']) if k=='title' else x==j['date']) else 'missing' if not x else 'wrong'
    want={n(p) for p in j['performers'] if n(p) in text}; got={n(p) for p in v.get('performers') or []}
    out['performers']='n/a' if not want else 'right' if want<=got and len(got)<=len(want)+3 else 'missing' if not got else 'wrong'
    return out
def main():
    with sync_playwright() as p:
        b=p.chromium.launch(executable_path=E,headless=True); x=b.new_context(viewport={'width':1400,'height':1000}); cur={}
        x.route('**/*',lambda r:r.fulfill(body=cur['html'],content_type='text/html; charset=utf-8') if r.request.is_navigation_request() else r.abort())
        for h,l in P.items():
            good=[j for j in l if j.get('status')==200 and n(j['title']) in n(open('data/picker/pages/'+j['file']).read())]
            if len(good)<2: continue
            pages=[]
            for j in good:
                cur['html']=re.sub(r'(?is)<script(?![^>]*ld\+json).*?</script>','',open('data/picker/pages/'+j['file']).read())
                g=x.new_page(); g.goto(j['url']); g.add_script_tag(path='extension/core.js') if False else g.evaluate(open('extension/core.js').read()); j['text']=n(g.evaluate('document.body.innerText')); j['dateon']=g.evaluate("d=>[...document.body.querySelectorAll('*')].some(e=>{const x=SN.textOf(e);return x.length<80&&[SN.date(x,'dmy'),SN.date(x,'mdy')].includes(d)})",j['date']); pages.append((j,g))
            T={1:collections.defaultdict(collections.Counter),2:collections.defaultdict(collections.Counter)}; bad=collections.Counter(); ex=set()
            for a,(ja,ga) in enumerate(pages):
                R1=ga.evaluate(LEARN,ja); jb,gb=pages[(a+1)%len(pages)]; R2=gb.evaluate(REFINE,[jb,R1])
                if a==0: print('==',h,len(pages),'pages; learned on the first:'); [print('    ',k,json.dumps(v)[:330]) for k,v in R1['fields'].items()]
                for m,R,skip in((1,R1,{a}),(2,R2,{a,(a+1)%len(pages)})):
                    for i,(j,g) in enumerate(pages):
                        if i in skip: continue
                        o=g.evaluate('R=>SN.run(document,R)',R); v=judge(o['values'],j,j['text'])
                        for k,y in v.items():
                            if k not in R['fields'] and y!='n/a': y='not learned'
                            T[m][k][y]+=1
                            if y in('wrong','missing') and k not in o['shaky']: bad[k]+=1
                            if y in('wrong','missing') and m==1: ex.add((k,y,str(o['values'].get(k))[:70],str(j['title' if k=='title' else k])[:60]))
            for m in T:
                if any(T[m].values()): print('  learned from',m,'page(s):',{k:dict(v) for k,v in T[m].items()})
            print('  wrong without a warning:',dict(bad)); [print('    e.g.',e) for e in sorted(ex)[:8]]
            for _,g in pages: g.close()
        b.close()
if __name__=='__main__': main()
