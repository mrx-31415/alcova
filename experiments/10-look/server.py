"""Serves the design with the real library behind them. It can only read: server.py [port]"""
import http.client,json,os,re,sqlite3,sys,threading,tomllib,urllib.parse as U
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
from PIL import Image,ImageOps
sys.path.insert(0,os.path.join(os.path.dirname(os.path.abspath(__file__)),'../09-v1-schema')); from body import body
# Tags that a plugin worked out from measurements. Alcova does that itself.
MANAGED="coalesce(description,'') like '%Managed By: PBC Plugin%'"
HERE=os.path.dirname(os.path.abspath(__file__)); PORT=int(sys.argv[1]) if len(sys.argv)>1 else 8591; APP=int(os.environ.get('APP','8590'))
TOKEN=open('data/token').read().strip(); BLOBS=tomllib.load(open('data/config.toml','rb'))['stash_blobs']; PICS='data/look-pics'; os.makedirs(PICS,exist_ok=True)
READ_ONLY={'/api/v1/scenes/query','/api/v1/scenes/facets','/api/v1/names'}
TYPES={'.html':'text/html; charset=utf-8','.css':'text/css','.js':'text/javascript','.woff2':'font/woff2'}
L=threading.local()
def db(q,*a):
    if not hasattr(L,'c'): L.c=sqlite3.connect('file:data/stash-source.sqlite?mode=ro',uri=True); L.c.row_factory=sqlite3.Row
    return [dict(r) for r in L.c.execute(q,a)]
def size(m):
    g=re.match(r'^\s*(\d{2,3})\s*([A-Za-z]{0,4})\s*(?:-\s*(\d{2,3})\s*-\s*(\d{2,3}))?\s*$',m or ''); return (int(g[1]),g[2].upper() or None,g[3] and int(g[3]),g[4] and int(g[4])) if g else (None,)*4
def performers():
    n={r['p']:r['n'] for r in db('select performer_id p,count(*) n from performers_scenes group by 1')}; out=[]; tags={}
    for r in db(f'select performer_id p,tag_id t from performers_tags where tag_id not in (select id from tags where {MANAGED})'): tags.setdefault(r['p'],[]).append(r['t'])
    for r in db('select id,name,gender,birthdate,death_date,country,hair_color hair,height,measurements,rating,favorite,image_blob pic from performers'):
        r['bust'],r['cup'],r['waist'],r['hips']=size(r['measurements']); r['scenes']=n.get(r['id'],0); r['tags']=tags.get(r['id'],[]); r['body']=body(r['height'],r['measurements']); out.append(r)
    return out
ALL=performers()
COVER={r['id']:r['cover_blob'] for r in db('select id,cover_blob from scenes where cover_blob is not null')}
def everything():
    "Names and other names of everything, for searching all kinds at once."
    out=[]
    for kind,t,n in (('performers','performer','select performer_id,count(*) from performers_scenes group by 1'),('tags','tag','select tag_id,count(*) from scenes_tags group by 1'),('studio','studio','select studio_id,count(*) from scenes where studio_id is not null group by 1')):
        num=dict(tuple(r.values()) for r in db(n)); alias={}
        for r in db(f'select {t}_id i,alias from {t}_aliases'): alias.setdefault(r['i'],[]).append(r['alias'])
        for r in db(f"select id,name{',image_blob pic' if t=='performer' else ''} from {t}s"+(f' where not {MANAGED}' if t=='tag' else '')):
            if not r['name'].startswith('['): out.append((kind,r['id'],r['name'],r.get('pic'),num.get(r['id'],0),[r['name'].lower(),*(a.lower() for a in alias.get(r['id'],[]))],alias.get(r['id'],[])))
    return out
NAMES=everything(); TAGS={r['id']:r['name'] for r in db("select id,name from tags where id in (select tag_id from performers_tags) and name not like '[%' and not "+MANAGED)}
def find(q):
    q=q.strip().lower(); out={'performers':[],'tags':[],'studio':[]}
    if not q: return out
    for kind,i,name,pic,n,low,alias in NAMES:
        best=min(((0 if x==q else 1 if x.startswith(q) else 2 if ' '+q in x else 3)+(1.5 if k else 0),k) for k,x in enumerate(low) if q in x) if any(q in x for x in low) else None
        if best: out[kind].append((best[0],-n,{'id':i,'name':name,'pic':pic,'scenes':n,'also':alias[best[1]-1] if best[1] else None}))
    return {k:[x[2] for x in sorted(v,key=lambda x:x[:2])[:8 if k=='tags' else 6]] for k,v in out.items()}
def performer(i):
    r=db('select * from performers where id=?',i)
    if not r: return None
    r=r[0]; r['bust'],r['cup'],r['waist'],r['hips']=size(r['measurements']); r['pic']=r.pop('image_blob'); r['body']=body(r['height'],r['measurements'])
    r['aliases']=[x['alias'] for x in db('select alias from performer_aliases where performer_id=? order by 1',i)]; r['urls']=[x['url'] for x in db('select url from performer_urls where performer_id=? order by position',i)]
    return r
def picture(h,w):
    p=f'{PICS}/{h}-{w}.webp'
    if not os.path.exists(p):
        im=ImageOps.exif_transpose(Image.open(f'{BLOBS}/{h[:2]}/{h[2:4]}/{h}')).convert('RGB'); im.thumbnail((w,w*2),Image.LANCZOS,reducing_gap=3); t=f'{p}.{threading.get_ident()}'; im.save(t,'WEBP',quality=82); os.replace(t,p)
    return open(p,'rb').read()
WIDE={'480':480,'960':960,'1440':1440,None:960}
class H(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(self,*a): pass
    def send(self,code,body=b'',type='text/plain; charset=utf-8',**h):
        if not isinstance(body,bytes): body=json.dumps(body).encode(); type='application/json'
        self.send_response(code); self.send_header('content-type',type); self.send_header('content-length',str(len(body)))
        for k,v in h.items(): self.send_header(k.replace('_','-'),v)
        self.end_headers(); self.wfile.write(body)
    def do_GET(self): self.go(None)
    def do_POST(self): self.go(self.rfile.read(int(self.headers.get('content-length') or 0)))
    def go(self,body):
        u=U.urlsplit(self.path); q=dict(U.parse_qsl(u.query)); p=u.path
        try:
            if q.get('token')==TOKEN and p=='/': return self.send(303,location='/',set_cookie=f'alcova={TOKEN}; HttpOnly; SameSite=Lax; Path=/; Max-Age=31536000')
            if f'alcova={TOKEN}' not in (self.headers.get('cookie') or '').split('; '): return self.send(401,'Open the link with the access code.'.encode())
            if p.startswith('/api/v1/'):
                if body is not None and p not in READ_ONLY: return self.send(403,b'The designs can only read.')
                return self.proxy(body)
            if body is not None: return self.send(405)
            if p=='/d/performers': return self.send(200,{'people':ALL,'tags':TAGS})
            if p=='/d/find': return self.send(200,find(q.get('q','')))
            if m:=re.fullmatch(r'/d/performer/(\d+)',p): r=performer(int(m[1])); return self.send(200,r) if r else self.send(404)
            if m:=re.fullmatch(r'/d/pic/([0-9a-f]{32})',p): return self.send(200,picture(m[1],WIDE[q.get('w')]),'image/webp',cache_control='private, max-age=31536000, immutable')
            if m:=re.fullmatch(r'/d/cover/(\d+)',p):
                h=COVER.get(int(m[1]))
                if h and os.path.exists(f'{BLOBS}/{h[:2]}/{h[2:4]}/{h}'): return self.send(200,picture(h,WIDE[q.get('w')]),'image/webp',cache_control='private, max-age=31536000, immutable')
                self.path=f'/api/v1/scenes/{m[1]}/thumb'; return self.proxy(None)
            f={'/':'index.html'}.get(p,p[1:])
            if re.fullmatch(r'(index\.html|look\.css|look\.js|fonts/[a-z]+\.woff2)',f): return self.send(200,open(f'{HERE}/{f}','rb').read(),TYPES[os.path.splitext(f)[1]],cache_control='no-cache')
            self.send(404)
        except (BrokenPipeError,ConnectionResetError): self.close_connection=True
        except FileNotFoundError: self.send(404)
    def proxy(self,body):
        c=http.client.HTTPConnection('127.0.0.1',APP,timeout=60); h={k:v for k,v in self.headers.items() if k.lower() in('range','content-type','if-none-match')}; h['Authorization']='Bearer '+TOKEN
        c.request('GET' if body is None else 'POST',self.path,body,h); r=c.getresponse(); n=r.getheader('content-length'); self.send_response(r.status)
        for k,v in r.getheaders():
            if k.lower() in('content-type','content-length','content-range','accept-ranges','cache-control','etag'): self.send_header(k,v)
        if n is None and r.status not in(204,304): self.send_header('connection','close'); self.close_connection=True
        self.end_headers()
        while b:=r.read(65536): self.wfile.write(b)
        c.close()
ThreadingHTTPServer(('0.0.0.0',PORT),H).serve_forever()
