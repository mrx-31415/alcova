"""Time until the first piece of video: Stash's ffmpeg settings against better ones."""
import json,subprocess,time,statistics as st,sys
S=json.load(open('data/play/samples.json'))
def first(cmd):
    "ms until the first complete fragment (moof+mdat) is out"
    t=time.perf_counter(); p=subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.DEVNULL); b=bytearray(); pos=0; moof=False; ms=None
    while ms is None:
        d=p.stdout.read1(65536)
        if not d: break
        b+=d
        while len(b)>=pos+8:
            n=int.from_bytes(b[pos:pos+4],'big'); k=bytes(b[pos+4:pos+8])
            if k==b'mdat' and moof and len(b)>=pos+n: ms=(time.perf_counter()-t)*1000; break
            if len(b)<pos+n or n<8: break
            moof|=k==b'moof'; pos+=n
    p.kill(); p.wait(); return ms
X='-c:v libx264 -pix_fmt yuv420p -preset veryfast -crf 25 -sc_threshold 0'.split()
H=['ffmpeg','-hide_banner','-v','error']
stash=lambda f,s:H+['-ss',str(s),'-i',f]+X+'-movflags frag_keyframe+empty_moov -ac 2 -f mp4 -'.split()
fast=lambda f,s:H+['-ss',str(s),'-i',f]+X+'-tune zerolatency -g 60 -movflags empty_moov+default_base_moof -frag_duration 500000 -ac 2 -f mp4 -'.split()
copy=lambda f,s:H+['-ss',str(s),'-i',f]+'-c:v copy -tag:v hvc1 -c:a aac -ac 2 -movflags empty_moov+default_base_moof+frag_keyframe -f mp4 -'.split()
f0=lambda v:' '.join('  fail' if x is None else f'{x:6.0f}' for x in v)
print('ms to first video out; start, then 3 jumps per file (median over files)')
for k,l in S.items():
    r={}
    for name,c in (('stash',stash),('better settings',fast))+((('copy video',copy),) if l[0]['v'] in('h264','hevc') else ()):
        a=[]; b=[]
        for f in l:
            f0c=(lambda s:[x if x!='hvc1' or f['v']=='hevc' else 'avc1' for x in c(f['path'],s)])
            a.append(first(f0c(0))); b+=[first(f0c(round(f['dur']*q+i*7))) for i,q in enumerate((.3,.6,.85))]
        ok=lambda v:st.median([x for x in v if x]) if any(v) else float('nan'); r[name]=f"{ok(a):5.0f}/{ok(b):5.0f}"+(f" ({sum(x is None for x in a+b)} failed)" if None in a+b else '')
    print(f'{k:13}',' | '.join(f'{n} {v}' for n,v in r.items()),flush=True)
t=[]
for _ in range(10): a=time.perf_counter(); subprocess.run(['ffmpeg','-version'],stdout=subprocess.DEVNULL); t.append((time.perf_counter()-a)*1000)
print('starting ffmpeg at all: %.0f ms'%st.median(t))
for k in ('wmv 720p+','mpeg4','hevc 1080','4K h264'):
    f=S[k][-1]; a=time.perf_counter(); subprocess.run(['ffprobe','-v','error','-show_streams',f['path']],stdout=subprocess.DEVNULL); print('open + probe',k,round((time.perf_counter()-a)*1000),'ms')
