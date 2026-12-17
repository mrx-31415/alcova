"""Plays, jumps, reaches the end and jumps back in real Firefox."""
import base64,json,os,subprocess,sys,time,urllib.request,sqlite3,statistics as st
R=os.path.abspath('data/play/ff'); os.makedirs(R,exist_ok=True); PORT=8597
S=json.load(open('data/play/samples.json')); c=sqlite3.connect('file:data/library.db?mode=ro',uri=True)
srv=subprocess.Popen(['target/release/alcova-prototype','serve','--listen',f'127.0.0.1:{PORT}'],stdout=subprocess.PIPE,stderr=open(R+'/srv.log','w'),text=True)
gd=subprocess.Popen(['geckodriver','--port','4556','--profile-root',R],stdout=open(R+'/gd.log','w'),stderr=subprocess.STDOUT)
for _ in range(120):
    try: urllib.request.urlopen('http://127.0.0.1:4556/status',timeout=2); urllib.request.urlopen(f'http://127.0.0.1:{PORT}/',timeout=2); break
    except urllib.error.HTTPError: break
    except OSError: time.sleep(.5)
def rq(m,p,b=None):
    r=urllib.request.Request('http://127.0.0.1:4556'+p,None if b is None else json.dumps(b).encode(),{'content-type':'application/json'},method=m)
    try: return json.load(urllib.request.urlopen(r,timeout=90))['value']
    except urllib.error.HTTPError as e: raise SystemExit(p+': '+e.read().decode()[:500])
try:
    tok=open('data/token').read().strip(); U=f'http://127.0.0.1:{PORT}'
    s='/session/'+rq('POST','/session',{'capabilities':{'alwaysMatch':{'moz:firefoxOptions':{'args':['-headless'],'prefs':{'media.autoplay.default':0,'media.autoplay.blocking_policy':0}}}}})['sessionId']
    js=lambda c,*a:rq('POST',s+'/execute/sync',{'script':c,'args':list(a)})
    aj=lambda c,*a:rq('POST',s+'/execute/async',{'script':c,'args':list(a)})
    rq('POST',s+'/timeouts',{'script':60000}); rq('POST',s+'/url',{'url':f'{U}/?token={tok}'}); time.sleep(2)
    print('Firefox can play HEVC here:',js("return MediaSource.isTypeSupported('video/mp4; codecs=\"hvc1.1.6.L153.B0\"')"),'AC-3:',js("return MediaSource.isTypeSupported('video/mp4; codecs=\"ac-3\"')"))
    # the app's own player code, on a bare page element
    JS=[f for f in os.listdir('web/dist/assets') if f.endswith('.js')][0]
    SHOW="""const [id,done]=arguments; const t=performance.now(); const v=document.querySelector('dialog video'); done(!!v)"""
    WAIT="""const [to,done]=arguments; const v=document.querySelector('dialog video'); const t=performance.now(); let n=0;
      if(to!==null) v.currentTime=to; v.muted=true; v.play().catch(()=>{});
      const f=()=>{ const bad=document.querySelector('dialog .bad')?.textContent; if(bad) return done({bad}); if(performance.now()-t>20000) return done({bad:'nothing after 20 s, state '+v.readyState+' at '+v.currentTime});
        if(!v.seeking && v.readyState>=3 && (to===null||Math.abs(v.currentTime-to)<3) && v.currentTime>(to??0)) return done({ms:performance.now()-t,at:v.currentTime,how:v.dataset.how,err:window.__err,w:v.videoWidth,h:v.videoHeight,d:v.duration}); setTimeout(f,5)}; f()"""
    PLAYFOR="""const [sec,done]=arguments; const v=document.querySelector('dialog video'); let stalls=0; const w=()=>stalls++; v.addEventListener('waiting',w); const a=v.currentTime,q=v.getVideoPlaybackQuality(),d0=q.droppedVideoFrames,t0=q.totalVideoFrames;
      setTimeout(()=>{v.removeEventListener('waiting',w); const q=v.getVideoPlaybackQuality(); let ahead=0; for(let i=0;i<v.buffered.length;i++) if(v.currentTime>=v.buffered.start(i)&&v.currentTime<=v.buffered.end(i)) ahead=v.buffered.end(i)-v.currentTime; done({moved:v.currentTime-a,stalls,ahead,dropped:q.droppedVideoFrames-d0,frames:q.totalVideoFrames-t0})},sec*1000)"""
    for k,f in [(k,f) for k,l in S.items() for f in l if not sys.argv[1:] or k in sys.argv[1:]]:
        scene=c.execute('select id from scenes where file_id=?',(f['id'],)).fetchone()
        if not scene: print(k,'no scene'); continue
        rq('POST',s+'/url',{'url':f'{U}/?scene={scene[0]}'})
        for _ in range(60):
            if js("return !!document.querySelector('dialog video')"): break
            time.sleep(.05)
        else: print(k,'dialog did not open'); continue
        js("window.__err=[];const v=document.querySelector('dialog video');v.addEventListener('error',()=>window.__err.push([v.currentTime,v.error?.code,v.error?.message]),true)")
        a=aj(WAIT,None)
        if 'bad' in a: print(f'{k:13} START FAILED',a['bad'][:160]); js("document.querySelector('dialog')?.close()"); time.sleep(.5); continue
        p=aj(PLAYFOR,5); j=[aj(WAIT,round(f['dur']*q+i*7)) for i,q in enumerate((.3,.6,.85,.1,.5,.2))]
        j.append(aj(WAIT,f['dur']-2.5)); time.sleep(3.5); ended=js("return document.querySelector('dialog video').ended"); back=aj(WAIT,round(f['dur']*.4)); j.append(back)
        ms=[x['ms'] for x in j if 'ms' in x]; bad=[x['bad'] for x in j if 'bad' in x]
        print(f"{k:13} {a['how']:8} {a['w']}x{a['h']} 5 s played {p['moved']:.1f}, stalls {p['stalls']}, dropped {p['dropped']}/{p['frames']}, {p['ahead']:.0f} s ready | jumps ms {' '.join(f'{x:.0f}' for x in ms)} {bad or ''} | ended {ended} | errors {js('return window.__err')} | length off by {abs(a['d']-f['dur']):.1f} s",flush=True)
        if k=='wmv 720p+': open(R+'/play.png','wb').write(base64.b64decode(rq('GET',s+'/screenshot')))
        js("document.querySelector('dialog')?.close()"); time.sleep(.7)
    time.sleep(1); print('helpers left:',subprocess.run(['pgrep','-cP',str(srv.pid)],capture_output=True,text=True).stdout.strip(),'(3 wait on purpose)')
    rq('DELETE',s)
finally: gd.terminate(); srv.terminate()
