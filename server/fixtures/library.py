"""Makes a whole made-up library and moves it into Alcova: python3 library.py ALCOVA_PROGRAM FOLDER
Every picture and video in it is drawn by ffmpeg; every name is invented."""
import datetime,hashlib,os,random,shutil,sqlite3,subprocess,sys
program,out=os.path.abspath(sys.argv[1]),os.path.abspath(sys.argv[2]); here=os.path.dirname(os.path.abspath(__file__)); r=random.Random(4)
if os.path.exists(out):
    assert os.path.exists(out+'/made-up'),f'{out} exists and is not a made-up library'
    shutil.rmtree(out)
for d in('videos/new','more/deeper','blobs','generated/screenshots','generated/vtt'): os.makedirs(f'{out}/{d}')
open(out+'/made-up','w').close()
def ff(*a): subprocess.run(['ffmpeg','-v','error','-y',*a],check=True,stdin=subprocess.DEVNULL)
SOUND=['-f','lavfi','-i','sine=frequency=330:duration=24']
def video(name,*codec,size='640x360'): ff('-f','lavfi','-i',f'testsrc2=size={size}:rate=24:duration=24',*SOUND,*codec,'-shortest',f'{out}/{name}')
H=['-c:v','libx264','-preset','veryfast','-g','48','-pix_fmt','yuv420p']
# One that plays as it is, one in another container with sound few browsers know, and one nothing plays.
video('plain.mp4',*H,'-c:a','aac','-movflags','+faststart'); video('sound.mkv',*H,'-c:a','ac3'); video('old.wmv','-c:v','wmv2','-b:v','900k','-c:a','wmav2')
os.link(out+'/plain.mp4',out+'/more/deeper/Fresh start.mp4') # in no library yet
KINDS=[('plain.mp4','h264','aac','mp4'),('sound.mkv','h264','ac3','matroska'),('old.wmv','wmv2','wmav2','asf')]
ff('-i',out+'/plain.mp4','-an','-t','4','-vf','scale=320:-2',out+'/preview.mp4'); ff('-i',out+'/plain.mp4','-vf','fps=81/24,scale=160:90,tile=9x9','-frames:v','1',out+'/sprite.jpg')
def picture(n,w,h):
    f=f'{out}/p.jpg'; ff('-f','lavfi','-i',f'gradients=size={w}x{h}:seed={n}:nb_colors=3:duration=1','-frames:v','1','-q:v','3',f); b=open(f,'rb').read(); m=hashlib.md5(b).hexdigest(); os.makedirs(f'{out}/blobs/{m[:2]}/{m[2:4]}',exist_ok=True); shutil.move(f,f'{out}/blobs/{m[:2]}/{m[2:4]}/{m}'); return m
covers=[picture(i,1920 if i%2 else 1280,720) for i in range(12)]
small_cover=picture(12,480,270)
photos=[picture(100+i,360 if i==0 else 720,480 if i==0 else 1280 if i%2 else 1920) for i in range(6)]
c=sqlite3.connect(out+'/stash.sqlite'); c.executescript(open(here+'/stash.sql').read()); c.execute('insert into schema_migrations values(86)')
def add(t,**v): c.execute(f'insert into {t}({",".join(chr(34)+k+chr(34) for k in v)}) values({",".join("?"*len(v))})',list(v.values()))
T='2024-01-01T00:00:00Z'
STAMP=int(datetime.datetime.fromisoformat(T.replace('Z','+00:00')).timestamp())
for h in covers+[small_cover]+photos: add('blobs',checksum=h)
add('folders',id=1,path='/stash'); add('folders',id=2,path='/stash/new',parent_folder_id=1)
TAGS=['Place','Beach','Forest','City','Mood','Calm','Lively','Rainy','Boat','Bicycle','Picnic','Sunset','Morning','Lighthouse','Red door']
for i,n in enumerate(TAGS,1): add('tags',id=i,name=n,created_at=T,updated_at=T,favorite=0)
for p,k in((1,2),(1,3),(1,4),(5,6),(5,7),(5,8),(5,4)): add('tags_relations',parent_id=p,child_id=k)
add('tag_aliases',tag_id=2,alias='Seaside')
add('studio_aliases',studio_id=2,alias='Night Quay'); add('studio_stash_ids',studio_id=1,endpoint='https://box.example/graphql',stash_id='00000000-0000-4000-8000-000000000001',updated_at=T)
for i,(n,up) in enumerate([('Blue Harbour',None),('Harbour Nights',1),('Paper Kite',None),('North Window',None)],1): add('studios',id=i,name=n,parent_id=up,created_at=T,updated_at=T,favorite=0)
PEOPLE=[('Ada Birch','1990-05-10',172,'34C-25-36','Natural'),('Bea Linden','1985-01-02',160,'32A-24-33','Natural'),('Cleo Marsh','1986-11-20',181,'36DD-27-39','Fake'),('Dora Vale',None,None,None,None),('Edda Frost','1979-07-07',168,'34D-26-38','Natural'),('Felix Moor','1988-03-03',185,None,None)]
for i,(n,b,h,m,t) in enumerate(PEOPLE,1): add('performers',id=i,name=n,birthdate=b,birthdate_precision=0 if b else None,height=h,measurements=m,fake_tits=t,gender='MALE' if n=='Felix Moor' else 'FEMALE',image_blob=photos[i-1] if i!=4 else None,favorite=0,created_at=T,updated_at=T,rating=90 if i==1 else None)
add('performer_aliases',performer_id=1,alias='Adele Birch')
for p,t in((1,7),(3,7),(3,6)): add('performers_tags',performer_id=p,tag_id=t)
A=['Quiet','Golden','Windy','Late','Hidden','First','Long','Bright','Slow','Silver']; B=['Morning','Harbour','Garden','Letter','Window','Summer','Road','Kitchen','Island','Train']
for i in range(1,151):
    f,v,a,box=KINDS[i-1 if i<=3 else 0]; name=f'{i:03} '+A[i%10].lower()+os.path.splitext(f)[1]; h=f'{i:016x}'
    # The time it was changed is the one the library says: a full scan then finds it unchanged, and keeps the made-up lengths.
    os.link(f'{out}/{f}',f'{out}/videos/new/{name}'); os.utime(f'{out}/videos/new/{name}',(STAMP,STAMP)); add('files',id=i,basename=name,parent_folder_id=2,size=os.path.getsize(f'{out}/{f}'),mod_time=T,created_at=T,updated_at=T)
    add('video_files',file_id=i,duration=24.0 if i<=3 else 24.0+(143 if i==144 else i)*20,video_codec=v,format=box,audio_codec=a,width=3840 if i%25==0 else 640,height=2160 if i%25==0 else 1080 if i%2 else 720,frame_rate=24.0,bit_rate=900000); add('files_fingerprints',file_id=i,type='oshash',fingerprint=h)
    # 141 and 142 are one file twice; 143 and 144 look alike and are as long; 145 and 146 look alike, and one is longer.
    if i in (141,142): add('files_fingerprints',file_id=i,type='md5',fingerprint='made-up-copy')
    if 143<=i<=146: add('files_fingerprints',file_id=i,type='phash',fingerprint=(0x0f0f0f0f0f0f0f0f if i<145 else 0x3333333333333333)^(i%2))
    if i%2: os.link(out+'/preview.mp4',f'{out}/generated/screenshots/{h}.mp4')
    if i%3: os.link(out+'/sprite.jpg',f'{out}/generated/vtt/{h}_sprite.jpg')
    if i==8: # captions beside its file
        for k,w in (('en','Hello from the harbour'),('de.forced','Hallo vom Hafen')): open(f'{out}/videos/new/{os.path.splitext(name)[0]}.{k}.srt','w').write(f'1\n00:00:00,000 --> 00:00:20,000\n{w}\n')
    if i==4: os.makedirs(f'{out}/generated/markers/{h}'); os.link(out+'/sprite.jpg',f'{out}/generated/markers/{h}/10.jpg') # one moment with Stash's picture
    add('scenes',id=i,title=None if i==7 else f'{A[i%10]} {B[i//10%10]} {i}',details='A made-up story about a day that went on for longer than anyone had planned. '*(9 if i==1 else 1),date=None if i==9 else f'20{10+i%14:02}-{i%12+1:02}-{i%27+1:02}',rating=80 if i%10==0 else None,studio_id=None if i==9 else i%4+1,organized=0,created_at=f'2024-{i%12+1:02}-01T00:00:00Z',updated_at=T,resume_time=0,play_duration=0,cover_blob=small_cover if i==3 else covers[i%12],date_precision=0)
    add('scenes_files',scene_id=i,file_id=i,primary=1)
    for t in sorted({i%15+1,i*7%15+1,2 if i%5==0 else 9}): add('scenes_tags',scene_id=i,tag_id=t)
    for p in sorted({i%5+1,*([6] if i%4==0 else [])}): add('performers_scenes',scene_id=i,performer_id=p)
    for k in range(3 if i%3==1 else 0): add('scene_markers',id=i*10+k,title='',seconds=4.0+6*k,primary_tag_id=k+9,scene_id=i,created_at=T,updated_at=T)
    if i%30==0: add('scenes_view_dates',scene_id=i,view_date='2024-05-01T10:00:00Z')
add('scene_urls',scene_id=1,position=0,url='https://example.com/one'); add('scene_stash_ids',scene_id=1,endpoint='https://example.com/graphql',stash_id='abc',updated_at=T)
for k in('performer','studio','tag'): add(f'{k}_stash_ids',**{f'{k}_id':1 if k!='tag' else 2},endpoint='https://example.com/graphql',stash_id=f'{k}-1',updated_at=T) # links to StashDB, which a copy brings along
add('saved_filters',id=1,name='At the beach',mode='SCENES',find_filter='{"sort":"date","direction":"DESC"}',object_filter='{"tags":{"modifier":"INCLUDES","value":{"items":[{"id":"2"}],"excluded":[],"depth":-1}}}')
c.commit(); c.close(); os.remove(f'{out}/videos/new/005 first.mp4') # one whose file is gone
subprocess.run([program,'--data',out+'/data','move-from-stash',out+'/stash.sqlite','--pictures',out+'/blobs','--map',f'/stash={out}/videos','--start'],check=True,stdout=subprocess.DEVNULL)
# As if scans had found some of them: one that nobody looked up yet, and ones that nothing was found for, one for each kind of client.
c=sqlite3.connect(out+'/data/alcova.db'); c.executemany("insert into new_scenes(scene_id,state,at) values((select s.id from scenes s join files f on f.id=s.file_id where f.name like ?),?,0)",[(f'{i:03} %','new' if i==20 else 'looked') for i in range(20,27)])
c.execute("insert into server_settings values('link_icons','false')"); c.commit(); c.close()  # tests never ask other sites
open(out+'/data/config.toml','w').write(f"stash_generated = '{out}/generated'\n"); open(out+'/data/plugins.toml','w').write('built_in = false\n'); print(out+'/data') # tests ask nobody on the internet
