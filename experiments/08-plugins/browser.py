"""Plugin-made covers, scrolling with badges, settings and forms at desktop and phone size."""
import json,subprocess,time,urllib.request,os
from concurrent.futures import ThreadPoolExecutor
from playwright.sync_api import sync_playwright
P=8595; D='data/plug'; U=f'http://127.0.0.1:{P}'
srv=subprocess.Popen(['target/release/alcova-prototype','--data',D,'serve','--listen',f'127.0.0.1:{P}'],stdout=subprocess.PIPE,stderr=open(D+'/srv.log','w'),text=True); srv.stdout.readline(); T=open(D+'/token').read().strip()
def rq(p,b=None,raw=False):
    r=urllib.request.Request(U+(p if raw else '/api/v1'+p),None if b is None else json.dumps(b).encode(),{'authorization':'Bearer '+T,'content-type':'application/json'})
    with urllib.request.urlopen(r,timeout=90) as x: d=x.read(); return d if raw else (json.loads(d) if d else None)
page=lambda o=0:rq('/scenes/query',{'offset':o,'limit':60,'sort':'created_at','desc':True})['items']
def covers(o,n=24):
    l=page(o)[:n]; t=time.perf_counter()
    with ThreadPoolExecutor(6) as ex: z=list(ex.map(lambda x:(len(rq(x['thumb'],raw=True)),time.perf_counter()-t),l))
    return f"{len(z)} covers, first after {min(a[1] for a in z):.1f} s, all after {max(a[1] for a in z):.1f} s"
FPS="""async sec=>{const b=document.querySelector('.scroll'); let t0=performance.now(),last=t0,worst=0,n=0,slow=0; return await new Promise(r=>{const f=t=>{const d=t-last; last=t; if(n++){worst=Math.max(worst,d); if(d>34)slow++} b.scrollTop+=40; if(t-t0>sec*1000) r({fps:Math.round(n/((t-t0)/1000)),worst:Math.round(worst),slow}); else requestAnimationFrame(f)}; requestAnimationFrame(f)})}"""
try:
    for p in ('badges','quick-rate','cover-moment','chaos'): rq('/plugins/'+p,{'enabled':p in('badges','quick-rate')} | ({'settings':{'mode':'slow'}} if p=='chaos' else {}))
    rq('/slots/covers',None) if False else None
    print('covers built in:      ',covers(3000)); rq('/plugins/cover-moment',{'enabled':True}); time.sleep(.5); rq('/slots/covers','cover-moment'); print('link changed:',page()[0]['thumb'][-16:]); print('covers by plugin:     ',covers(3000)); print('again:                ',covers(3000))
    rq('/plugins/chaos',{'enabled':True,'settings':{'mode':'hang'}}); time.sleep(.5); rq('/slots/covers','chaos'); print('covers, plugin hangs: ',covers(3000)); print('next page meanwhile:  ',covers(3060))
    time.sleep(1); print('chaos after hanging:',[ (x['running'],x['restarts'],x['trouble']) for x in rq('/plugins')['plugins'] if x['id']=='chaos'])
    rq('/plugins/chaos',{'enabled':True,'settings':{'mode':'crash'}}); time.sleep(.5); print('covers, plugin crashes:',covers(3120))
    rq('/plugins/chaos',{'enabled':False}); urllib.request.urlopen(urllib.request.Request(U+'/api/v1/slots/covers',b'null',{'authorization':'Bearer '+T,'content-type':'application/json'}))
    with sync_playwright() as pw:
        b=pw.chromium.launch(executable_path=os.path.expanduser('~/.cache/ms-playwright/chromium-1234/chrome-linux64/chrome') if os.path.exists(os.path.expanduser('~/.cache/ms-playwright/chromium-1234/chrome-linux64/chrome')) else None)
        for name,o in (('desktop',dict(viewport={'width':1600,'height':900})),('phone',dict(viewport={'width':412,'height':915},device_scale_factor=2,has_touch=True,is_mobile=True))):
            c=b.new_context(**o); g=c.new_page(); errs=[]; g.on('pageerror',lambda e:errs.append(str(e))); g.goto(f'{U}/?token={T}'); g.wait_for_selector('.badge',timeout=8000); time.sleep(1)
            if name=='phone': cd=c.new_cdp_session(g); cd.send('Emulation.setCPUThrottlingRate',{'rate':4})
            for what,on,ch in (('no plugins',False,None),('badges',True,None),('badges + slow chaos',True,'slow'),('badges + crashing chaos',True,'crash'),('badges + flooding chaos',True,'flood')):
                rq('/plugins/badges',{'enabled':on}); rq('/plugins/chaos',{'enabled':bool(ch)}|({'settings':{'mode':ch}} if ch else {})); time.sleep(1); g.evaluate("document.querySelector('.scroll').scrollTop=0"); time.sleep(.5)
                print(f'{name:8} {what:24}',g.evaluate(FPS,5),flush=True)
            rq('/plugins/chaos',{'enabled':True,'settings':{'mode':'wrong badges'}}); g.evaluate("document.querySelector('.scroll').scrollTop=0"); time.sleep(1.5)
            g.screenshot(path=f'{D}/{name}-grid.png'); rq('/plugins/chaos',{'enabled':False})
            g.get_by_role('button',name='Plugins',exact=True).click(); time.sleep(.5); g.locator('section section',has_text='Handy badges').get_by_role('button',name='Settings').click(); time.sleep(.3); g.screenshot(path=f'{D}/{name}-settings.png')
            g.get_by_label('Long from').fill('20'); g.get_by_role('button',name='Save').click(); g.get_by_text('Saved',exact=True).wait_for(timeout=3000); g.get_by_role('button',name='Close plugins').click(); time.sleep(1); print(name,'badges after the new setting:',g.locator('.badge.accent').count())
            g.locator('.card').first.click(); g.get_by_role('button',name='Rate with questions').click(); g.get_by_label('Would watch again').check(); time.sleep(.2); g.locator('.answer').scroll_into_view_if_needed(); g.screenshot(path=f'{D}/{name}-form.png'); g.locator('.answer').get_by_role('button',name='Save').click(); g.get_by_text('Rated 3.5').wait_for(timeout=3000); print(name,'form works; page errors:',errs,'sideways scroll:',g.evaluate("document.documentElement.scrollWidth>innerWidth")); rq('/plugins/badges',{'enabled':True,'settings':{}}); c.close()
        b.close()
finally: srv.terminate(); srv.wait()
