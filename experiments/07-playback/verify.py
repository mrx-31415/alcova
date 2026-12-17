"""Does every start work, decode, and keep sound and picture in step?"""
src=open("experiments/07-playback/encoder_settings.py").read().split("\nif __name__")[0]; exec(src)
n=bad=0
for k,l in S.items():
    for f in l:
        for s in (0,3,round(f['dur']*.5)):
            for cv in ((True,False) if f['v'] in('h264','hevc') else (False,)):
                n+=1; bad+=(ours(f,s,cv,f['a']=='aac') is None) and (print('FAIL',k,s,cv) or 1)
print(n,'starts,',bad,'failed')
def whole(b):
    pos=end=0
    while pos+8<=len(b):
        z=int.from_bytes(b[pos:pos+4],'big'); k=b[pos+4:pos+8]
        if z<8 or pos+z>len(b): break
        pos+=z
        if k==b'mdat': end=pos
    return b[:end]
for k,l in S.items():
    for f in l:
        s=round(f['dur']*.5)
        for cv in ((True,False) if f['v'] in('h264','hevc') else (False,)):
            p=subprocess.Popen(['target/release/alcova-prototype','play'],stdin=subprocess.PIPE,stdout=subprocess.PIPE); p.stdin.write((json.dumps(dict(path=f['path'],start=s,copy_video=cv,copy_audio=f['a']=='aac'))+'\n').encode()); p.stdin.close()
            b=p.stdout.read(12_000_000 if 'K' in k else 3_000_000); p.kill(); p.wait(); open('data/play/o.mp4','wb').write(whole(b))
            e=subprocess.run(['ffmpeg','-v','error','-i','data/play/o.mp4','-f','null','-'],capture_output=True,text=True).stderr.splitlines()
            def q(a): return [float(x.split(',')[0]) for x in subprocess.run(['ffprobe','-v','error','-select_streams',a,'-show_entries','packet=pts_time','-of','csv=p=0','data/play/o.mp4'],capture_output=True,text=True).stdout.split() if x.split(',')[0] not in('','N/A')] or [float('nan')]
            v,a=sorted(q('v')),q('a'); gap=max([y-x for x,y in zip(v,v[1:])] or [0])
            print(f"{k:13} {'copy' if cv else 'conv'} asked {s:5}: video {v[0]:8.2f}-{v[-1]:8.2f} (longest gap {gap:.2f}) sound {min(a):8.2f}-{max(a):8.2f} | errors {len(e)}",e[0][-90:] if e else '',flush=True)
