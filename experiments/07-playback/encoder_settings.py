"""Encoder settings and thread counts: first picture, speed and size."""
import sys; src=open('experiments/07-playback/ours.py').read().split("if __name__")[0]; exec(src)
import struct,select,os
def speed(f,s,x,th,cv=False,h=0,secs=5):
    "seconds of video made per second"
    p=ready(); p.stdin.write((json.dumps(dict(path=f['path'],start=s,copy_video=cv,copy_audio=f['a']=='aac',threads=th,height=h,x264=x))+'\n').encode()); p.stdin.close(); t=time.perf_counter(); b=bytearray(); total=0
    while time.perf_counter()-t<secs:
        d=p.stdout.read1(1<<20)
        if not d: break
        b+=d
    el=time.perf_counter()-t; p.kill(); p.wait(); i=0; last=0; ts=90000
    m=b.find(b'mdhd'); ts=struct.unpack('>I',b[m+16:m+20])[0] if m>0 else 90000
    while True:
        i=b.find(b'tfdt',i)
        if i<0 or i+16>len(b): break
        if b[i-24+0:i] and b[i+4]==1:
            # track id sits in the tfhd just before
            j=b.rfind(b'tfhd',0,i); tr=struct.unpack('>I',b[j+8:j+12])[0]
            if tr==1: last=struct.unpack('>Q',b[i+8:i+16])[0]/ts
        i+=4
    return (last-s)/el, len(b)*8/max(last-s,.1)/1e6
def fails():
    for k,l in S.items():
        for f in l:
            if f['v'] not in('h264','hevc'): continue
            for i,q in enumerate((0,.3,.6,.85)):
                s=round(f['dur']*q+i*7) if q else 0; m=ours(f,s,True,f['a']=='aac')
                if m is None: print('FAIL',k,f['v'],f['a'],round(f['dur']),s)
if __name__=='__main__':
    fails()
    V={'now':"rc-lookahead=10:sync-lookahead=0:bframes=2:scenecut=0",'no lookahead':"rc-lookahead=0:sync-lookahead=0:bframes=0:scenecut=0:mbtree=0",'zerolatency':"rc-lookahead=0:sync-lookahead=0:bframes=0:scenecut=0:mbtree=0:sliced-threads=1",'superfast-like':"rc-lookahead=0:sync-lookahead=0:bframes=0:scenecut=0:mbtree=0:subme=1:trellis=0:ref=1:me=dia"}
    for k in ('wmv 720p+','hevc 1080','4K h264'):
        f=S[k][0]; s=round(f['dur']*.3)
        for n,x in V.items():
            for th in (4,8):
                m=[ours(f,s+i*61,False,f['a']=='aac',x,th) for i in range(3)]; v=speed(f,s,x,th); print(f'{k:10} {n:15} threads {th}: first {st.median(m):5.0f} ms, speed {v[0]:5.1f}x, {v[1]:4.1f} Mbit/s',flush=True)
