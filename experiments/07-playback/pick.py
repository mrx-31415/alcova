"""Picks up to three files of every awkward kind from the library, into data/play/samples.json."""
import json,os,random,sqlite3
random.seed(5); c=sqlite3.connect('file:data/library.db?mode=ro',uri=True); os.makedirs('data/play',exist_ok=True)
W={'wmv 720p+':"video_codec in('wmv3','vc1') and height>=720",'wmv small':"video_codec in('wmv2','wmv1','wmv3') and height<720",'vp6':"video_codec='vp6f'",'mpeg4':"video_codec='mpeg4'",'hevc+ac3 mkv':"video_codec='hevc' and audio_codec='ac3' and name like '%.mkv'",'hevc 1080':"video_codec='hevc' and audio_codec='aac' and height=1080",'h264 mkv':"video_codec='h264' and name like '%.mkv'",'h264 1080':"video_codec='h264' and height=1080 and audio_codec='aac' and name like '%.mp4'",'4K h264':"video_codec='h264' and height>=2000"}
out={}
for k,w in W.items():
    r=c.execute(f"select f.id,d.path||'/'||f.name,f.video_codec,f.audio_codec,f.width,f.height,f.duration,f.bit_rate,f.frame_rate from files f join folders d on d.id=f.folder_id where missing_since is null and duration>400 and {w}").fetchall()
    out[k]=[dict(zip('id path v a w h dur br fps'.split(),(os.path.join(os.environ['MEDIA'],x[1].lstrip('/')) if i==1 else x[i] for i in range(9)))) for x in random.sample(r,min(3,len(r)))]
    print(k,len(r),'files,',len(out[k]),'picked')
json.dump(out,open('data/play/samples.json','w'))
