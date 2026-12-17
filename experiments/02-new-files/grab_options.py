"""Ways of grabbing 25 phash frames: one by one, in parallel, in one process."""
import json,subprocess as sp,time,os,sys
from concurrent.futures import ThreadPoolExecutor as P
S=sys.argv[1]; L=os.environ['MEDIA']; F=json.load(open(S+'/sample.json'))
def drop(p):
    fd=os.open(p,os.O_RDONLY); os.posix_fadvise(fd,0,0,os.POSIX_FADV_DONTNEED); os.close(fd)
def run(a): return sp.run(['ffmpeg','-v','error','-nostdin','-y']+a,stdout=sp.PIPE,stderr=sp.PIPE,check=True).stdout
def T(f,p): drop(p); t=time.time(); f(); return time.time()-t
def one(p,t,pre=()): return run([*pre,'-ss',f'{t:.3f}','-i',p,'-frames:v','1','-vf','scale=160:-2','-c:v','bmp','-f','rawvideo','-'])
def par(n,pre): 
    def f(p,d):
        with P(n) as x: list(x.map(lambda t:one(p,t,pre),[.05*d+i*.9*d/25 for i in range(25)]))
    return f
def multi(p,d):
    a=[]; fc=''
    for i in range(25): a+=['-threads','1','-ss',f'{.05*d+i*.9*d/25:.3f}','-t','0.2','-i',p]; fc+=f'[{i}:v]trim=end_frame=1,scale=160:-2,setpts=0[v{i}];'
    run(a+['-filter_complex',fc+''.join(f'[v{i}]' for i in range(25))+'concat=n=25:v=1[o]','-map','[o]','-fps_mode','passthrough','-c:v','bmp','-f','rawvideo','-'])
def prev_stash(p,d):
    t='data/work/pv'
    for i in range(12): run(['-ss',str(i*d/12),'-i',p,'-t','0.75','-max_muxing_queue_size','1024','-c:v','libx264','-vf','scale=640:-2','-pix_fmt','yuv420p','-profile:v','high','-level','4.2','-preset','slow','-crf','21','-threads','4','-strict','-2','-an',f'{t}{i}.mp4'])
    open(t+'.txt','w').write(''.join(f"file '{t}{i}.mp4'\n" for i in range(12))); run(['-f','concat','-safe','0','-i',t+'.txt','-c','copy',t+'.mp4'])
def prev_one(preset):
    def f(p,d):
        a=[]
        for i in range(12): a+=['-threads','2','-ss',str(i*d/12),'-t','0.75','-i',p]
        run(a+['-filter_complex',''.join(f'[{i}:v]scale=640:-2,fps=30,setsar=1,format=yuv420p[v{i}];' for i in range(12))+''.join(f'[v{i}]' for i in range(12))+'concat=n=12:v=1[o]','-map','[o]','-c:v','libx264','-preset',preset,'-crf','23','-an','-movflags','+faststart',S+f'/one_{preset}.mp4'])
    return f
V={'phash seq (Stash)':par(1,()),'phash par8 thr1':par(8,('-threads','1')),'phash par4 thr2':par(4,('-threads','2')),'phash 1 proc':multi,'prev Stash slow':prev_stash,'prev 1proc veryfast':prev_one('veryfast'),'prev 1proc medium':prev_one('medium')}
def spr(n,pre,k):
    def f(p,d):
        with P(n) as x: list(x.map(lambda t:one(p,t,pre),[i*d/81 for i in range(81)]))
    return f
V['sprite81 seq (Stash)']=spr(1,(),81); V['sprite81 par8 keyframe']=spr(8,('-threads','1','-skip_frame','nokey','-noaccurate_seek'),81)
sel=[F[0],F[4],F[7],F[10]]
print(f"{'':26}",*[f"{f['kind']:>10}" for f in sel])
for n,f in V.items():
    r=[]
    for x in sel:
        try: r.append(f"{T(lambda:f(L+x['rel'],x['duration']),L+x['rel']):10.2f}")
        except sp.CalledProcessError as e: r.append('FAIL '+e.stderr.decode()[-80:].strip())
    print(f'{n:26}',*r,flush=True)
for g in ['pv.mp4','one_veryfast.mp4','one_medium.mp4']: print(g,os.path.getsize(S+'/'+g)//1000,'KB')
