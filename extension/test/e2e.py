import json,sys,glob,shutil,re,subprocess,time,urllib.request; sys.path.insert(0,'extension/test')
from playwright.sync_api import sync_playwright
import importlib.util
sp=importlib.util.spec_from_file_location('fake','extension/test/fakesite.py'); fake=importlib.util.module_from_spec(sp); sp.loader.exec_module(fake)
E=glob.glob(__import__('os').path.expanduser('~/.cache/ms-playwright/chromium-1234/chrome-linux*/chrome'))[0]
shutil.rmtree('data/picker/ext',ignore_errors=True); shutil.copytree('extension','data/picker/ext',ignore=shutil.ignore_patterns('test')); shutil.rmtree('data/picker/profile',ignore_errors=True)
m=json.load(open('extension/manifest.json')); m['host_permissions']=['http://*/*','https://*/*']; json.dump(m,open('data/picker/ext/manifest.json','w')) # a test can't press the toolbar button that grants access
srv=subprocess.Popen([sys.executable,'extension/test/fakesite.py']); time.sleep(1)
try:
  with sync_playwright() as p:
    import os; X=os.path.abspath('data/picker/ext')
    c=p.chromium.launch_persistent_context('data/picker/profile',executable_path=E,headless=False if '--show' in sys.argv else True,args=[f'--disable-extensions-except={X}',f'--load-extension={X}'],viewport={'width':1300,'height':900})
    w=c.service_workers[0] if c.service_workers else c.wait_for_event('serviceworker',timeout=15000)
    errs=[]; g=c.new_page(); g.on('pageerror',lambda e:errs.append(str(e)))
    tab=lambda:w.evaluate("async()=>(await chrome.tabs.query({active:true,currentWindow:true}))[0].id")
    P=lambda s:g.locator('#snx-host').locator(s)
    U='http://127.0.0.1:8599'; g.goto(U+'/'); w.evaluate('t=>start(t)',tab()); P('.rec').wait_for()
    P('.rec').click()
    g.click('button.yes'); g.click('input.q'); g.keyboard.type('Anna Vale'); g.click('button.go'); g.wait_for_url('**/search*'); P('.rec').wait_for()
    g.locator('a.hit',has_text='Anna Vale').last.click(); g.wait_for_url('**/star/*'); P('.rec').wait_for(); time.sleep(.5)
    g.click('button.more'); g.wait_for_selector('.born'); P('.rec').click(); time.sleep(.3); print('recorded:',P('.m').inner_text())
    def pick(f,sel): P(f'button[data-field={f}]').click(); g.locator(sel).first.click()
    pick('title','h1'); v=P('input[data-value=title]'); v.fill('Anna Vale'); v.blur()
    pick('date','.born'); print('asks:',P('.m').inner_text()); P('button[data-order=dmy]').click()
    pick('studio','.from'); pick('performers','a[href^="/alias/Ann"]')
    g.screenshot(path='data/picker/panel.png'); print('panel:',{f:P(f'input[data-value={f}]').input_value() for f in('title','date','studio','performers')})
    P('.save').click(); time.sleep(.3); print(P('.m').inner_text())
    R=w.evaluate("async()=>(await chrome.storage.local.get('recipes')).recipes['127.0.0.1']"); print('steps:',[(s['do'],s.get('text'),'named' if s.get('named') else '','maybe' if s.get('maybe') else '') for s in R['steps']]); print('fields:',json.dumps(R['fields'])[:700])
    def all_(t):
        ok=0; T=[]
        for n,d,city,al in fake.P:
            t0=time.time()
            try: o=w.evaluate('q=>run("127.0.0.1",{query:q})',n); v=o['values']; good=v.get('title')==n and v.get('date')==d and v.get('studio')==city and v.get('performers')==al
            except Exception as e: o=str(e)[:150]; good=False
            T.append(time.time()-t0); ok+=good
            if not good: print('   ',n,'->',o)
            elif o['shaky'] and n=='Bea Stone': print('    flagged for a check:',o['shaky'])
        print(t,ok,'of',len(fake.P),'right, about %.1f s each'%(sum(T)/len(T)))
    all_('search, pick, open, read:')
    try: w.evaluate('q=>run("127.0.0.1",{query:q})','Nobody Here')
    except Exception as e: print('unknown name:',str(e).split('\n')[0][-60:])
    c.clear_cookies(); print('with the age question again:',w.evaluate('q=>run("127.0.0.1",{query:q})','Gia Holt')['values'].get('title'))
    print('straight to a page:',w.evaluate('u=>run("127.0.0.1",{at:u})',U+'/star/5')['values'])
    urllib.request.urlopen(U+'/redesign').read(); all_('after a redesign:'); print('errors',errs)
    print('tabs left open',len(c.pages)); c.close()
finally: srv.kill()
