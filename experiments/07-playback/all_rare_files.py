"""Every file that needs any work, started at three places."""
import os
src=open("experiments/07-playback/encoder_settings.py").read().split("\nif __name__")[0]; exec(src)
import sqlite3,collections,threading
from concurrent.futures import ThreadPoolExecutor
c=sqlite3.connect('file:data/library.db?mode=ro',uri=True)
q="select f.id,d.path||'/'||f.name,f.video_codec,f.audio_codec,f.width,f.height,f.duration,f.name from files f join folders d on d.id=f.folder_id where missing_since is null and video_codec is not null and (video_codec not in('h264','hevc') or coalesce(audio_codec,'') not in('aac','mp3','') or not (lower(name) like '%.mp4' or lower(name) like '%.m4v'))"
F=[dict(zip('id path v a w h dur'.split(),(os.environ['MEDIA']+x[1].lstrip('/') if i==1 else x[i] for i in range(7)))) for x in c.execute(q)]
res=collections.Counter(); ms=collections.defaultdict(list); lock=threading.Lock()
def one(f):
    for s in (0,round(f['dur']*.47),max(0,round(f['dur']-8))):
        cv=f['v'] in('h264','hevc'); m=ours(f,s,cv,f['a']=='aac',th=2)
        with lock: res['ok' if m else 'fail']+=1; ms['copy' if cv else 'convert'].append(m) if m else print('FAIL',f['id'],f['v'],f['a'],f"{f['w']}x{f['h']}",round(f['dur']),s)
with ThreadPoolExecutor(2) as ex: list(ex.map(one,F))
print(len(F),'files',dict(res),{k:f'median {st.median(v):.0f} ms, slowest {max(v):.0f}' for k,v in ms.items()})
