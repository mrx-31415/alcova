"""Shrinking 4K, decoding alone, and several conversions at once."""
import os
src=open("experiments/07-playback/encoder_settings.py").read().split("\nif __name__")[0]; exec(src)
from concurrent.futures import ThreadPoolExecutor
print('load',os.getloadavg())
print('-- failing conversions')
for k,l in S.items():
    for n,f in enumerate(l):
        for i,q in enumerate((0,.3,.6,.85)):
            s=round(f['dur']*q+i*7) if q else 0
            if ours(f,s,False,f['a']=='aac') is None:
                import sqlite3; print('FAIL',k,'file',n,f['v'],f['a'],f"{f['w']}x{f['h']}",'dur',round(f['dur']),'at',s)
N="rc-lookahead=0:sync-lookahead=0:bframes=0:scenecut=0:mbtree=0"
Q=N+":subme=1:trellis=0:ref=1:me=dia"
print('-- shrinking 4K, 3 files, speed over 8 s')
for h in (1080,720):
    for n,x in (('no lookahead',N),('superfast-like',Q)):
        v=[speed(f,round(f['dur']*.3),x,8,h=h,secs=8) for f in S['4K h264']]; m=[ours(f,round(f['dur']*.3)+61,False,True,x,8,h) for f in S['4K h264']]
        print(f'4K->{h} {n:15} first {st.median(m):5.0f} ms, speeds',' '.join(f'{a[0]:.1f}x' for a in v),f'{st.median([a[1] for a in v]):.1f} Mbit/s',flush=True)
print('-- decode only, 4K and 1080 hevc (ffmpeg, 8 threads)')
for k in ('4K h264','hevc 1080','wmv 720p+'):
    f=S[k][0]; t=time.perf_counter(); subprocess.run(['ffmpeg','-v','error','-threads','8','-ss',str(round(f['dur']*.3)),'-t','20','-i',f['path'],'-an','-f','null','-']); print(k,f'{20/(time.perf_counter()-t):.1f}x')
print('-- several at once (speed of each)')
for k,h in (('wmv 720p+',0),('hevc 1080',0),('4K h264',1080)):
    for c in (2,3,4):
        with ThreadPoolExecutor(c) as ex: v=list(ex.map(lambda i:speed(S[k][i%len(S[k])],200+i*40,Q if h else N,4,h=h,secs=8)[0],range(c)))
        print(k,c,' '.join(f'{a:.1f}x' for a in v),flush=True)
print('load',os.getloadavg())
