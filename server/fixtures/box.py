"""A made-up service that answers like StashDB, for tests: python3 box.py PORT [PICTURE]. Its key is `made-up-key`.
It knows every real file, and a few scenes by name. Every name in it is invented."""
import json,sys
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
port=int(sys.argv[1])
pic=lambda w,h:[{'url':f'http://127.0.0.1:{port}/picture','width':w,'height':h}]
def person(i,name,gender='FEMALE'): return {'as':None,'performer':{'id':i,'name':name,'disambiguation':None,'aliases':[],'gender':gender,'merged_ids':[],'urls':[],'images':pic(600,800),'birth_date':'1994-06-01','death_date':None,'ethnicity':'CAUCASIAN','country':'SE','eye_color':'GREEN','hair_color':'RED','height':171,'measurements':{'band_size':32,'cup_size':'B','waist':24,'hip':34},'breast_type':'NATURAL','career_start_year':2016,'career_end_year':None,'tattoos':None,'piercings':None}}
def scene(i,title,seconds,people,prints=()): return {'id':i,'title':title,'code':None,'details':'A made-up day, written down by a made-up service.','director':None,'duration':seconds,'date':'2023-04-05','production_date':None,'urls':[{'url':f'https://example.com/{i}'}],'images':pic(1600,900),
    'studio':{'id':'st','name':'Paper Kite','aliases':[],'parent':None},'tags':[{'id':'t1','name':'Beach','aliases':[]},{'id':'t2','name':'Kites in the wind','aliases':[]}],'performers':people,'fingerprints':[{'algorithm':a,'hash':h,'duration':seconds} for a,h in prints]}
several=lambda *sizes:[{'url':f'http://127.0.0.1:{port}/picture?{i}','width':w,'height':h} for i,(w,h) in enumerate(sizes)]
PEOPLE=[person('nell','Nell Harrow')['performer'],person('ada','Ada Birch')['performer'],{**person('dora','Dora Vale')['performer'],'images':several((900,600),(700,1000),(600,800))},person('gus','Gwen Alder')['performer']]
cat=lambda i,n,g:{'id':i,'name':n,'group':g,'description':None}
TAGS=[{'id':'t1','name':'Beach','aliases':['Seaside','Shore'],'description':'Where the sand meets the water.','category':cat('c1','Location','SCENE')},{'id':'t2','name':'Sunsets','aliases':[],'category':cat('c2','Time of day','SCENE')},
    {'id':'t3','name':'Bicycle','aliases':['Bike'],'category':cat('c3','Props','ACTION')},{'id':'t4','name':'Forest','aliases':[],'category':cat('c1','Location','SCENE')},
    {'id':'t5','name':'Lighthouse','aliases':['Red door'],'category':cat('c1','Location','SCENE')},{'id':'t6','name':'Calm','aliases':['Morning'],'category':cat('c4','Mood','SCENE')}]
NAMED=[scene('kites','A Field of Kites',24,[person('gus','Gwen Alder'),person('adele','Adele Birch')]),scene('kites-2','A Field of Kites, part two',900,[])]
class H(BaseHTTPRequestHandler):
    def log_message(self,*a): pass
    def send(self,body,kind):
        self.send_response(200); self.send_header('content-type',kind); self.send_header('content-length',str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        path,_,n=self.path.partition('?')
        # What follows a JPEG isn't read, but makes it another file.
        self.send(open(sys.argv[2],'rb').read()+n.encode() if path=='/picture' and len(sys.argv)>2 else b'here','image/jpeg')
    def do_POST(self):
        q=json.loads(self.rfile.read(int(self.headers['content-length']))); v=q.get('variables') or {}; t=q['query']
        if self.headers.get('ApiKey')!='made-up-key': a={'errors':[{'message':'not authorized'}],'data':None}
        elif 'me{' in t: a={'data':{'me':{'name':'robin'}}}
        elif 'findScenesBySceneFingerprints' in t: a={'data':{'findScenesBySceneFingerprints':[[scene('file-'+p['hash'],'The Morning Ferry',24,[person('nell','Nell Harrow'),person('ada','Ada Birch')],[('OSHASH',p['hash'])]) for p in f if p['algorithm']=='OSHASH' and not p['hash'].startswith('0000')] for f in v['f']]}}
        elif 'queryTags' in t: a={'data':{'queryTags':{'count':len(TAGS),'tags':TAGS if v.get('p',1)==1 else []}}}
        elif 'searchScene' in t: a={'data':{'searchScene':[s for s in NAMED if any(len(w)>4 and w in s['title'].lower() for w in v['t'].lower().split())]}}
        elif 'findPerformer' in t: a={'data':{'findPerformer':next((x for x in PEOPLE if x['id']==v['i']),None)}}
        elif 'searchPerformer' in t: a={'data':{'searchPerformer':[x for x in PEOPLE if v['t'].lower() in x['name'].lower()]}}
        elif 's0:findScene' in t: a={'data':{'s'+k[1:]:next((s for s in NAMED if s['id']==i),None) for k,i in v.items()}}
        else: a={'data':{'findScene':next((s for s in NAMED if s['id']==v['i']),None)}}
        self.send(json.dumps(a).encode(),'application/json')
ThreadingHTTPServer(('127.0.0.1',port),H).serve_forever()
