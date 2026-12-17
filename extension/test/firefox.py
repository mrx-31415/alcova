"""Runs the packed extension in desktop Firefox at a phone's width, with the real toolbar button."""
import base64,json,os,subprocess,sys,time,urllib.request
R=os.path.abspath('data/picker/ff'); os.makedirs(R,exist_ok=True)
srv=subprocess.Popen([sys.executable,'extension/test/fakesite.py'],stderr=subprocess.DEVNULL); gd=subprocess.Popen(['geckodriver','--port','4555','--allow-system-access','--profile-root',R],stdout=open(R+'/gd.log','w'),stderr=subprocess.STDOUT); time.sleep(3)
def rq(m,p,b=None):
    r=urllib.request.Request('http://127.0.0.1:4555'+p,None if b is None else json.dumps(b).encode(),{'content-type':'application/json'},method=m)
    try: return json.load(urllib.request.urlopen(r,timeout=90))['value']
    except urllib.error.HTTPError as e: raise SystemExit(p+': '+e.read().decode()[:500])
PRESS="const {ExtensionParent}=ChromeUtils.importESModule('resource://gre/modules/ExtensionParent.sys.mjs'); const e=WebExtensionPolicy.getByID('companion@stash-next.local').extension; ExtensionParent.apiManager.global.browserActionFor(e).triggerAction(window); return 'yes'"
try:
    s='/session/'+rq('POST','/session',{'capabilities':{'alwaysMatch':{'moz:firefoxOptions':{'args':['-headless']}}}})['sessionId']
    js=lambda c,*a:rq('POST',s+'/execute/sync',{'script':c,'args':list(a)})
    def chrome(c):
        rq('POST',s+'/moz/context',{'context':'chrome'})
        try: return js(c)
        finally: rq('POST',s+'/moz/context',{'context':'content'})
    def until(f,what,t=12):
        e=time.time()+t
        while time.time()<e:
            v=f()
            if v: return v
            time.sleep(.2)
        raise SystemExit('never happened: '+what)
    rq('POST',s+'/moz/addon/install',{'addon':base64.b64encode(open('extension/companion.xpi','rb').read()).decode(),'temporary':True}); rq('POST',s+'/window/rect',{'width':450,'height':900})
    U='http://127.0.0.1:8599'; rq('POST',s+'/url',{'url':U+'/'})
    el=lambda q:list(rq('POST',s+'/element',{'using':'css selector','value':q}).values())[0]
    tap=lambda q:rq('POST',s+f'/element/{el(q)}/click',{})
    P="document.getElementById('snx-host')?.shadowRoot"; panel=lambda c:js(f"const r={P}; return r && ({c})"); ptap=lambda q:js(f"{P}.querySelector(arguments[0]).click()",q)
    print('pressed:',chrome(PRESS))
    ask=until(lambda:chrome("const n=PopupNotifications.panel.firstElementChild; return PopupNotifications.isPanelOpen&&n&&n.button&&(n.getAttribute('label')||n.id)") or panel('1'),'permission question'); print('asks:',ask)
    if ask!=1: time.sleep(1); chrome("PopupNotifications.panel.firstElementChild.button.click()")
    until(lambda:panel("r.querySelector('.rec')&&1"),'panel'); print('panel fills width:',panel("r.querySelector('.p').getBoundingClientRect().width>=innerWidth-1"))
    ptap('.rec'); time.sleep(.4); tap('button.yes'); tap('input.q'); rq('POST',s+f'/element/{el("input.q")}/value',{'text':'Anna Vale'}); tap('button.go')
    until(lambda:js("return location.pathname==='/search'") and panel("r.querySelector('.rec')&&1"),'panel after the search'); time.sleep(.4)
    js("[...document.querySelectorAll('a.hit')].forEach(a=>{if(a.textContent==='Anna Vale')a.id='x'})"); tap('#x')
    until(lambda:js("return location.pathname.startsWith('/star')") and panel("r.querySelector('.rec')&&1"),'panel on the result'); time.sleep(.4); tap('button.more'); until(lambda:js("return !!document.querySelector('.born')"),'details'); ptap('.rec'); time.sleep(.4); print(panel("r.querySelector('.m').textContent"))
    def pick(f,q): ptap(f'button[data-field={f}]'); small=panel("r.querySelector('.p').getBoundingClientRect().height"); tap(q); return small
    print('sheet height while pointing:',round(pick('title','h1')),'of',js('return innerHeight')); js(f"const i={P}.querySelector('input[data-value=title]'); i.value='Anna Vale'; i.dispatchEvent(new Event('change'))")
    pick('date','.born'); ptap('button[data-order=dmy]'); pick('studio','.from'); pick('performers','a[href^="/alias/Ann"]'); 
    open(R+'/pick.png','wb').write(base64.b64decode(rq('GET',s+'/screenshot'))); ptap('.stop'); time.sleep(.2); open(R+'/panel.png','wb').write(base64.b64decode(rq('GET',s+'/screenshot')))
    ptap('.save'); time.sleep(.5); print(panel("r.querySelector('.m').textContent"))
    rq('POST',s+'/url',{'url':U+'/star/5'}); tap('button.more'); time.sleep(.6); chrome(PRESS)
    until(lambda:panel("r.querySelector('.rec')&&1"),'panel on another page'); print('another page:',panel("[...r.querySelectorAll('input')].map(i=>i.value).filter(Boolean)"))
    rq('DELETE',s)
finally: gd.terminate(); srv.terminate()
