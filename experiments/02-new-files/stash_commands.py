"""Baseline: the same ffmpeg commands Stash runs, two tasks at a time."""
import json,subprocess as sp,time,os,sys
from concurrent.futures import ThreadPoolExecutor as P
S=sys.argv[1]; F=json.load(open(S+'/sample.json')); W=S+'/base'; os.makedirs(W,exist_ok=True); log=[]
if len(sys.argv)>2: F=[F[int(sys.argv[2])]]
def run(a,c='ffmpeg'): return sp.run([c,'-v','error']+a,stdin=sp.DEVNULL,stdout=sp.PIPE,stderr=sp.PIPE,check=True).stdout
def shot(p,t): return run(['-y','-ss',str(t),'-i',p,'-frames:v','1','-vf','scale=160:-2','-c:v','bmp','-f','rawvideo','-'])
def probe(f,p): run(['-of','json','-show_format','-show_streams',p],'ffprobe')
def cover(f,p): run(['-y','-ss',str(.2*f['duration']),'-i',p,'-frames:v','1','-q:v','2','-f','image2',f"{W}/{f['scene']}.jpg"])
def phash(f,p): [shot(p,.05*f['duration']+i*.9*f['duration']/25) for i in range(25)]
def sprite(f,p): [shot(p,i*f['duration']/81) for i in range(81)]
def preview(f,p):
    t=f"{W}/{f['scene']}_"
    for i in range(12): run(['-y','-ss',str(i*f['duration']/12),'-i',p,'-t','0.75','-max_muxing_queue_size','1024','-c:v','libx264','-vf','scale=640:-2','-pix_fmt','yuv420p','-profile:v','high','-level','4.2','-preset','slow','-crf','21','-threads','4','-strict','-2','-an',f'{t}{i}.mp4'])
    open(t+'.txt','w').write(''.join(f"file '{t}{i}.mp4'\n" for i in range(12))); run(['-y','-f','concat','-safe','0','-i',t+'.txt','-c','copy',t+'all.mp4'])
def job(x):
    fn,f=x; s=time.time(); 
    try: fn(f,os.environ['MEDIA']+f['rel']); ok=True
    except sp.CalledProcessError as e: ok=False
    log.append((fn.__name__,time.time()-s,time.time()-t0,ok))
for f in F:
    fd=os.open(os.environ['MEDIA']+f['rel'],os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_DONTNEED); os.close(fd)
t0=time.time(); c0=os.times()
with P(2) as x: list(x.map(job,[(fn,f) for f in F for fn in (probe,cover,phash,sprite,preview)]))
c1=os.times(); print(f"Stash's commands: total {time.time()-t0:.1f} s for {len(F)} file(s), cpu {c1.children_user+c1.children_system-c0.children_user-c0.children_system:.0f} s")
for n in ('probe','cover','phash','sprite','preview'):
    t=sorted(l[1] for l in log if l[0]==n); print(f"  {n:8} median {t[len(t)//2]:6.2f}s max {t[-1]:6.2f}s last done {max(l[2] for l in log if l[0]==n):6.1f}s failed {sum(l[0]==n and not l[3] for l in log)}")
