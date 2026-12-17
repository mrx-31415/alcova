"""What starting ffmpeg, opening a file and one frame cost apart."""
import os
import json,resource,subprocess as sp,time
F=json.load(open('data/work/sample.json'))
def cost(a,n=6):
    r0=resource.getrusage(resource.RUSAGE_CHILDREN); t=time.time()
    for _ in range(n): sp.run(a,stdout=sp.DEVNULL,stderr=sp.DEVNULL)
    r=resource.getrusage(resource.RUSAGE_CHILDREN); return f"cpu {(r.ru_utime+r.ru_stime-r0.ru_utime-r0.ru_stime)/n*1000:5.0f} ms wall {(time.time()-t)/n*1000:5.0f} ms"
print('start only      ',cost(['ffmpeg','-version']))
for i in (1,4,7,10):
    f=F[i]; p=os.environ['MEDIA']+f['rel']; t=str(f['duration']*.41)
    print(f['kind'])
    print('  open file     ',cost(['ffprobe','-v','error',p]))
    print('  keyframe grab ',cost(['ffmpeg','-v','error','-threads','1','-skip_frame','nokey','-noaccurate_seek','-ss',t,'-i',p,'-frames:v','1','-vf','scale=160:-2','-c:v','bmp','-f','rawvideo','-']))
    print('  exact grab    ',cost(['ffmpeg','-v','error','-threads','1','-ss',t,'-i',p,'-frames:v','1','-vf','scale=160:-2','-c:v','bmp','-f','rawvideo','-']))
