"""SSIM of our hover previews and Stash's against the original."""
import json,subprocess as sp,sqlite3,re,os
S=os.environ.get('WORK','data/work'); F=json.load(open(S+'/sample.json')); src=sqlite3.connect('file:data/stash-source.sqlite?mode=ro',uri=True)
def ssim(p,t,ref,fps):
    r=sp.run(['ffmpeg','-nostdin','-i',p,'-ss',str(t),'-i',ref,'-filter_complex',f'[0:v]fps={fps},setpts=N,trim=end_frame=15,format=yuv420p[a];[1:v]scale=640:-2:flags=bicubic,fps={fps},setpts=N,trim=end_frame=15,format=yuv420p[b];[a][b]ssim','-frames:v','15','-f','null','-'],capture_output=True,text=True).stderr
    m=re.search(r'All:([\d.]+)',r); return float(m[1]) if m else None
for i in (0,2,4,6,7,9,10):
    f=F[i]; h=src.execute("select fingerprint from files_fingerprints where file_id=? and type='oshash'",(f['file'],)).fetchone()[0]; o=os.environ['MEDIA']+f['rel']
    n=f'{S}/newprev/{h}.mp4'; s=os.environ['STASH_GENERATED']+f'/screenshots/{h}.mp4'
    fps=sp.run(['ffprobe','-v','error','-select_streams','v','-show_entries','stream=r_frame_rate','-of','csv=p=0',n],capture_output=True,text=True).stdout.strip()
    d=lambda p:sp.run(['ffprobe','-v','error','-show_entries','format=duration','-of','csv=p=0',p],capture_output=True,text=True).stdout.strip()
    print(f"{f['kind']:10} ours SSIM {ssim(n,.05*f['duration'],o,fps)} {os.path.getsize(n)//1000} KB {d(n)} s {fps} fps | Stash SSIM {ssim(s,0,o,fps)} {os.path.getsize(s)//1000} KB {d(s)} s")
print('same moment, Stash command vs ours:'); A=[];B=[]
for i in (0,2,4,6,7,9,10):
    f=F[i]; h=src.execute("select fingerprint from files_fingerprints where file_id=? and type='oshash'",(f['file'],)).fetchone()[0]; o=os.environ['MEDIA']+f['rel']; t=str(.05*f['duration']); x=S+'/st.mp4'
    sp.run(['ffmpeg','-v','error','-nostdin','-y','-ss',t,'-i',o,'-t','0.75','-c:v','libx264','-vf','scale=640:-2','-pix_fmt','yuv420p','-profile:v','high','-level','4.2','-preset','slow','-crf','21','-an',x],check=True)
    n=f'{S}/newprev/{h}.mp4'; fps=sp.run(['ffprobe','-v','error','-select_streams','v','-show_entries','stream=r_frame_rate','-of','csv=p=0',n],capture_output=True,text=True).stdout.strip()
    A.append(ssim(x,t,o,fps)); B.append(ssim(n,t,o,fps))
print('Stash',[round(a,3) for a in A],'mean',round(sum(A)/7,4)); print('ours ',[round(a,3) for a in B],'mean',round(sum(B)/7,4))
