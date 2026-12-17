"""The same jumps on our server and on a plain one, to see whose fault a failure is."""
import os
import re,threading,http.server
src=open('experiments/07-playback/browser.py').read(); head,body=src.split("try:\n    tok=",1); exec(head)
F=S['4K h264'][0]
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(s,*a): pass
    def do_GET(s):
        if s.path!='/v': b=b'<video></video>'; s.send_response(200); s.send_header('content-type','text/html'); s.send_header('content-length',str(len(b))); s.end_headers(); s.wfile.write(b); return
        n=os.path.getsize(F['path']); m=re.match(r'bytes=(\d+)-(\d*)',s.headers.get('range') or ''); a=int(m[1]) if m else 0; z=int(m[2]) if m and m[2] else n-1
        s.send_response(206 if m else 200); s.send_header('content-type','video/mp4'); s.send_header('accept-ranges','bytes'); s.send_header('content-length',str(z-a+1)); m and s.send_header('content-range',f'bytes {a}-{z}/{n}'); s.end_headers()
        with open(F['path'],'rb') as f:
            f.seek(a); left=z-a+1
            try:
                while left>0: d=f.read(min(1<<17,left)); s.wfile.write(d); left-=len(d)
            except OSError: s.close_connection=True
h=http.server.ThreadingHTTPServer(('127.0.0.1',8596),H); h.daemon_threads=True; threading.Thread(target=h.serve_forever,daemon=True).start()
try:
    s='/session/'+rq('POST','/session',{'capabilities':{'alwaysMatch':{'moz:firefoxOptions':{'args':['-headless'],'prefs':{'media.autoplay.default':0,'media.autoplay.blocking_policy':0}}}}})['sessionId']
    rq('POST',s+'/timeouts',{'script':60000}); tok=open('data/token').read().strip(); scene=c.execute('select id from scenes where file_id=?',(F['id'],)).fetchone()[0]
    J="""const [src,done]=arguments; document.body.innerHTML='<video muted></video>'; const v=document.querySelector('video'); let errs=[],ok=0; const T=[500,1000,1400,160,880,360,1300,60,700,1100]; let d=0;
     const next=()=>{ if(!T.length) return done({ok,errs}); const t=T.shift(); let over=false; const fin=e=>{ if(over) return; over=true; clearTimeout(to); v.onseeked=v.onerror=null; if(e){errs.push([t,e]); v.src=src; v.onloadedmetadata=()=>{v.onloadedmetadata=null;v.play();next()}} else {ok++; setTimeout(next,400)} };
       const to=setTimeout(()=>fin('timeout'),10000); v.onseeked=()=>fin(); v.onerror=()=>fin(v.error.message.slice(-60)); v.currentTime=t; };
     v.src=src; v.onloadedmetadata=()=>{v.onloadedmetadata=null; v.play(); next()}"""
    for name,page,u in (('ours',f'http://127.0.0.1:{PORT}/?token={tok}',f'/api/v1/scenes/{scene}/stream'),('plain','http://127.0.0.1:8596/','/v'))*2:
        rq('POST',s+'/url',{'url':page}); time.sleep(1); print(name,rq('POST',s+'/execute/async',{'script':J,'args':[u]}),flush=True)
    rq('DELETE',s)
finally: gd.terminate(); srv.terminate()
