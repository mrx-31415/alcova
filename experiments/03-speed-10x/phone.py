"""The same as a phone: slow processor, Wi-Fi speed, touch."""
import os
import sys,time
from playwright.sync_api import sync_playwright
S=sys.argv[1]; T=open('data/big/token').read().strip(); U='http://127.0.0.1:8591'
E=__import__('glob').glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome'))[-1]
VIS="()=>{const b=document.querySelector('.scroll').getBoundingClientRect();const c=[...document.querySelectorAll('.slot')].filter(e=>{const r=e.getBoundingClientRect();return r.bottom>b.top&&r.top<b.bottom});return c.length&&c.every(e=>%s)}"
CARDS=VIS%"e.querySelector('.card')"; IMGS=VIS%"{const i=e.querySelector('img');return i&&i.complete&&i.naturalWidth}"
def run(p,name,phone):
    b=p.chromium.launch(executable_path=E)
    c=b.new_context(viewport={'width':412,'height':915},device_scale_factor=2.6,is_mobile=True,has_touch=True) if phone else b.new_context(viewport={'width':1920,'height':1080})
    c.add_cookies([{'name':'alcova','value':T,'url':U}]); g=c.new_page(); errs=[]; g.on('pageerror',lambda e:errs.append(str(e)))
    d=c.new_cdp_session(g); d.send('Network.enable')
    if phone:
        d.send('Emulation.setCPUThrottlingRate',{'rate':4}); d.send('Network.emulateNetworkConditions',{'offline':False,'latency':20,'downloadThroughput':30e6/8,'uploadThroughput':10e6/8})
    print('==',name)
    def step(n,act,*waits):
        t=time.perf_counter(); act(); r=[]
        for w in waits: g.wait_for_function(w,timeout=30000); r.append((time.perf_counter()-t)*1000)
        print(f'  {n:44}',' / '.join(f'{x:5.0f}' for x in r),'ms')
    step('first load, nothing cached (titles / pictures)',lambda:g.goto(U),CARDS,IMGS)
    tot="()=>document.querySelector('.status').innerText.split(' ')[0]"; t0=g.evaluate(tot); ch=f"()=>({tot})()!=='{t0}'"
    step('filter: 30+ min (counted / titles / pictures)',lambda:g.select_option('select[aria-label=Length]','30'),ch,CARDS,IMGS)
    first="()=>document.querySelector('.card')?.innerText||''"; f0=g.evaluate(first).replace('\\','\\\\').replace('`','')
    g.evaluate("t=>{window.__old=t}",g.evaluate(first)); step('sort by title (new titles / pictures)',lambda:g.select_option('select[aria-label="Sort by"]','title'),"()=>{const t=document.querySelector('.card')?.innerText;return t&&t!==window.__old}",IMGS)
    step('jump to the middle of the list',lambda:g.evaluate("document.querySelector('.scroll').scrollTop=document.querySelector('.scroll').scrollHeight/2"),CARDS,IMGS)
    step('open Browse with counts',lambda:g.click('button:has-text("Browse")'),"()=>document.querySelectorAll('.entry').length>20")
    step('switch to Tags',lambda:g.click('[role=tab]:has-text("Tags")'),"()=>document.querySelector('[role=tab].on').innerText.startsWith('Tags')&&document.querySelectorAll('.entry').length>20")
    t1=g.evaluate(tot); step('pick a tag (counted / titles)',lambda:g.locator('.entry').nth(6).click(),f"()=>({tot})()!=='{t1}'",CARDS)
    fr=g.evaluate("""async()=>{const s=document.querySelector('.scroll');let d=[],l=performance.now();for(let i=0;i<240;i++){s.scrollTop+=45;await new Promise(r=>requestAnimationFrame(r));const n=performance.now();d.push(n-l);l=n}d.sort((a,b)=>a-b);return [d[120],d[228],d[239],d.filter(x=>x>34).length]}""")
    print('  scrolling: median %.0f ms, 95%% %.0f, worst %.0f, frames dropped %d of 240'%tuple(fr))
    if phone:
        g.wait_for_timeout(300); step('preview plays after scrolling stops',lambda:None,"()=>{const v=document.querySelector('.card video');return v&&v.currentTime>0}")
        print('  fits the screen:',g.evaluate('document.documentElement.scrollWidth')<=412)
    g.add_style_tag(content="img,video{filter:blur(22px)!important}.title,.sub{filter:blur(5px)}"); g.screenshot(path=f'{S}/{"p" if phone else "d"}.png')
    g.click('button:has-text("Browse")'); g.wait_for_selector('.entry'); g.add_style_tag(content=".entry span:first-child,.chip{filter:blur(5px)}"); g.screenshot(path=f'{S}/{"p" if phone else "d"}b.png')
    print('  errors',errs); b.close()
with sync_playwright() as p: run(p,'desktop',False); run(p,'phone: 4x slower CPU, 30 Mbps Wi-Fi with 20 ms delay',True)
