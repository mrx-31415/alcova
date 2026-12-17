"""Grid in Chromium: time to titles and pictures, scrolling, hover previews."""
import os
import sys,time,json
from playwright.sync_api import sync_playwright
S=sys.argv[1]; T=open('data/token').read().strip(); U='http://127.0.0.1:8590'
blur="img,video{filter:blur(22px)!important}.title,.sub,h1,.details,.names button,.path{filter:blur(5px)}"
with sync_playwright() as p:
    b=p.chromium.launch(executable_path=os.path.expanduser('~/.cache/ms-playwright/chromium-1234/chrome-linux64/chrome')); c=b.new_context(viewport={'width':1600,'height':950}); g=c.new_page()
    errs=[]; g.on('pageerror',lambda e:errs.append(str(e))); g.on('console',lambda m:m.type=='error' and errs.append(m.text))
    assert c.request.get(U+'/api/v1/stats').status==401
    g.goto(U+'/?token='+T); g.wait_for_selector('.card'); assert 'token' not in g.url
    g.add_style_tag(content=blur)
    t=time.time(); g.reload(); g.wait_for_selector('.card'); print('reload to cards %.0f ms'%((time.time()-t)*1000))
    ready="()=>{const b=document.querySelector('.scroll').getBoundingClientRect();const c=[...document.querySelectorAll('.slot')].filter(e=>{const r=e.getBoundingClientRect();return r.bottom>b.top&&r.top<b.bottom});return c.length&&c.every(e=>{const i=e.querySelector('img');return i&&i.complete&&i.naturalWidth})}"
    g.wait_for_function(ready); print('  all visible images %.0f ms'%((time.time()-t)*1000))
    for f in (.5,.9,.25):
        t=time.time(); g.evaluate(f"document.querySelector('.scroll').scrollTop=document.querySelector('.scroll').scrollHeight*{f}")
        g.wait_for_timeout(30); g.wait_for_selector('.card'); g.wait_for_function("()=>{const b=document.querySelector('.scroll').getBoundingClientRect();return [...document.querySelectorAll('.slot')].filter(e=>{const r=e.getBoundingClientRect();return r.bottom>b.top&&r.top<b.bottom}).every(e=>e.querySelector('.card'))}"); a=time.time()
        g.wait_for_function(ready,timeout=60000); print('jump to %d%%: cards %.0f ms, images %.0f ms'%(f*100,(a-t)*1000,(time.time()-t)*1000))
    fr=g.evaluate("""async()=>{const s=document.querySelector('.scroll');let d=[],l=performance.now();for(let i=0;i<180;i++){s.scrollTop+=40;await new Promise(r=>requestAnimationFrame(r));const n=performance.now();d.push(n-l);l=n}d.sort((a,b)=>a-b);return [d[90],d[171],d[179]]}"""); print('scroll frame ms median/p95/max',[round(x,1) for x in fr])
    hov=[]
    for i in range(8,14):
        el=g.locator('.card').nth(i); g.mouse.move(2,2); t=time.time(); el.hover()
        try: g.wait_for_function("()=>{const v=document.querySelector('.card video');return v&&v.currentTime>0}",timeout=5000); hov.append(round((time.time()-t)*1000))
        except Exception: hov.append(None)
    print('hover to playing ms (includes 120 ms intent delay)',hov)
    g.mouse.move(2,2); g.locator('button:has-text("Jobs")').click(); g.wait_for_timeout(1500); g.add_style_tag(content=blur); g.screenshot(path=S+'/grid.png')
    g.locator('button[aria-label="Close jobs"]').click()
    g.fill('input[type=search]','sol'); g.wait_for_selector('.hit'); g.keyboard.press('ArrowDown'); g.keyboard.press('Enter'); g.wait_for_selector('.chip'); g.wait_for_timeout(400); n=g.inner_text('.status'); print('filtered:',n)
    h=g.url; g.reload(); g.wait_for_selector('.chip'); g.wait_for_function("()=>document.querySelector('.chip').innerText.indexOf('…')<0"); g.wait_for_selector('.card'); print('bookmark restores filter:',g.inner_text('.status').split(' ')[0]==n.split(' ')[0])
    g.go_back(); g.wait_for_timeout(500); print('after back:',g.inner_text('.status'), 'chips',g.locator('.chip').count())
    g.locator('.card').nth(3).click(); g.wait_for_selector('dialog video')
    try: g.wait_for_function("()=>document.querySelector('dialog video').readyState>=2||document.querySelector('dialog .bad')",timeout=15000)
    except Exception as e: print('player slow')
    print('player', g.evaluate("()=>{const v=document.querySelector('dialog video');return [v.readyState,v.videoWidth,v.error&&v.error.message]}"))
    g.add_style_tag(content=blur); g.screenshot(path=S+'/scene.png'); g.keyboard.press('Escape'); g.wait_for_timeout(300); print('dialog closed',g.locator('dialog').count()==0)
    g.set_viewport_size({'width':390,'height':800}); g.wait_for_timeout(800); g.screenshot(path=S+'/phone.png'); print('phone overflow',g.evaluate("document.documentElement.scrollWidth"))
    print('errors',errs[:5]); b.close()
