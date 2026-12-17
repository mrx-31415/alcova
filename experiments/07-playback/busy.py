"""Conversion speed while background work runs, polite or not."""
import os
src=open("experiments/07-playback/encoder_settings.py").read().split("\nif __name__")[0]; exec(src)
import shutil,threading
out=os.path.abspath('data/play/bg'); shutil.rmtree(out,ignore_errors=True); os.makedirs(out)
stop=False
def bg(nice,th):
    i=0
    while not stop:
        f=S['h264 1080'][i%3]; i+=1
        p=subprocess.Popen((['nice','-n','19'] if nice else [])+[B,'pass',f['path'],str(f['dur']),'0123456789abcdef',out,str(th)],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
        while p.poll() is None and not stop: time.sleep(.05)
        p.kill(); p.wait(); shutil.rmtree(out,ignore_errors=True); os.makedirs(out)
X="rc-lookahead=10:sync-lookahead=0:bframes=2:scenecut=0"
def measure(name):
    for k,n in(('wmv 720p+',1),('mpeg4',2)):
        f=S[k][n]; m=[ours(f,round(f['dur']*q),False,False) for q in(.2,.35,.5,.65,.8)]; v=speed(f,round(f['dur']*.3),X,4,secs=6)[0]
        print(f'{name:28} {k:10} {f["h"]}p start {st.median(m):4.0f} ms, speed {v:.1f}x',flush=True)
measure('nothing else running')
for name,nice,th in(('1 background core','',1),('1 background core, polite',1,1),('8 background cores','',8),('8 background cores, polite',1,8)):
    stop=False; t=threading.Thread(target=bg,args=(nice,th)); t.start(); time.sleep(1); measure(name); stop=True; t.join()
shutil.rmtree(out,ignore_errors=True)
