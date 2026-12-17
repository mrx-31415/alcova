"""The same for our own streamer."""
import json,subprocess,time,statistics as st,sys
sys.argv=['x']; exec(open('experiments/07-playback/stash_settings.py').read().split("f0=lambda")[0].split("X='-c:v")[0])
B='target/release/alcova-prototype'
def ready():
    p=subprocess.Popen([B,'play'],stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE); time.sleep(.12); return p
def ours(f,s,cv,ca=False,x=None,th=4,h=0):
    p=ready(); t=time.perf_counter(); j=dict(path=f['path'],start=s,copy_video=cv,copy_audio=ca,threads=th,height=h)
    if x is not None: j['x264']=x
    p.stdin.write((json.dumps(j)+'\n').encode()); p.stdin.close(); b=bytearray(); pos=0; moof=False; ms=None
    while ms is None:
        d=p.stdout.read1(65536)
        if not d: break
        b+=d
        while len(b)>=pos+8:
            n=int.from_bytes(b[pos:pos+4],'big'); k=bytes(b[pos+4:pos+8])
            if k==b'mdat' and moof and len(b)>=pos+n: ms=(time.perf_counter()-t)*1000; break
            if len(b)<pos+n or n<8: break
            moof|=k==b'moof'; pos+=n
    p.kill(); e=p.stderr.read().decode(); p.wait()
    if ms is None: print('   fail',e[:200])
    return ms
if __name__=='__main__':
    ok=lambda v:st.median([x for x in v if x]) if any(v) else float('nan')
    for k,l in S.items():
        r=[]
        for name,cv in (('convert',False),)+((('copy video',True),) if l[0]['v'] in('h264','hevc') else ()):
            a=[ours(f,0,cv,f['a']=='aac') for f in l]; b=[ours(f,round(f['dur']*q+i*7),cv,f['a']=='aac') for f in l for i,q in enumerate((.3,.6,.85))]
            r.append(f'{name} {ok(a):5.0f}/{ok(b):5.0f}')
        print(f'{k:13}',' | '.join(r),flush=True)
