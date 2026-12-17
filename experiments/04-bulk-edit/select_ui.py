"""Selecting, editing and undoing in the browser."""
import sys,time,os
os.environ.setdefault('DATA','data/bulk'); os.environ.setdefault('PORT','8592'); sys.path.insert(0,'experiments'); from t import call
from playwright.sync_api import sync_playwright
S=sys.argv[1]; T=open('data/bulk/token').read().strip(); U='http://127.0.0.1:8592'; E=__import__('glob').glob(os.path.expanduser('~/.cache/ms-playwright/chromium-*/chrome-linux*/chrome'))[-1]
f=call('/scenes/facets',{'limit':5000})[0]; tag=f['tags'][-1]; perf=f['performers'][0]; uniq=lambda k,x:[h for h in call('/suggest?q='+__import__('urllib.parse').parse.quote(x['name']))[0] if h['kind']==k][0]['id']==x['id']
tag=next(t for t in reversed(f['tags']) if uniq('tags',t)); perf=next(p for p in f['performers'] if uniq('performers',p))
cnt=lambda k,i:call('/scenes/query',{'filter':{'field':k,'op':'any','value':[i]},'limit':1})[0]['total']
with sync_playwright() as p:
    for phone in (False,True):
        b=p.chromium.launch(executable_path=E); c=b.new_context(**(dict(viewport={'width':412,'height':915},device_scale_factor=2,is_mobile=True,has_touch=True) if phone else dict(viewport={'width':1600,'height':900})))
        c.add_cookies([{'name':'alcova','value':T,'url':U}]); g=c.new_page(); errs=[]; g.on('pageerror',lambda e:errs.append(str(e)))
        if phone: c.new_cdp_session(g).send('Emulation.setCPUThrottlingRate',{'rate':4})
        g.goto(U); g.wait_for_selector('.card'); print('== phone' if phone else '== desktop')
        num=lambda:g.locator('.edit strong').inner_text()
        g.click('button:has-text("Select")'); g.locator('.card').nth(0).click(); g.locator('.card').nth(1).click(); print('  two clicks:',num())
        t=time.perf_counter(); g.click('button:has-text("Select all")'); g.wait_for_function("()=>[...document.querySelectorAll('.card')].every(c=>c.classList.contains('chosen'))"); print(f'  select all: {(time.perf_counter()-t)*1000:.0f} ms,',num())
        g.locator('.card').nth(2).click(); print('  minus one:',num())
        def do(change,x,k):
            before=cnt(k,x['id']); g.select_option('select[aria-label=Change]',label=change); i=g.locator('.find input'); i.fill(x['name']); g.locator('.hits button').first.click()
            t=time.perf_counter(); g.locator('.go').click(); g.wait_for_selector('.edit [role=status]'); g.wait_for_function("()=>!document.querySelector('.go').innerText.includes('Saving')"); ms=(time.perf_counter()-t)*1000
            s=g.locator('.edit [role=status]').inner_text().replace(x['name'],'<name>'); mid=cnt(k,x['id'])
            g.click('.edit button:has-text("Undo")'); g.wait_for_function("()=>document.querySelector('.edit [role=status]').innerText.startsWith('Undone')"); print(f'  {change}: {ms:.0f} ms | "{s}" | count {before} -> {mid} -> undo {cnt(k,x["id"])}')
        do('Add tag',tag,'tags')
        g.click('button:has-text("Select all")'); do('Remove performer',perf,'performers')
        g.click('button:has-text("Select all")'); g.add_style_tag(content="img,video{filter:blur(22px)!important}.title,.sub,.edit [role=status],.find{filter:blur(5px)}"); g.screenshot(path=f'{S}/sel{"p" if phone else "d"}.png')
        print('  fits:',g.evaluate('document.documentElement.scrollWidth<=innerWidth'),'errors',errs); b.close()
