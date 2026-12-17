# A made-up site: age question, search, look-alike results, details behind a button, varying layout.
import http.server,urllib.parse,html,sys
P=[('Anna Vale','1994-03-05','Prague',['Ann V']),('Anna Valentine','1990-11-21','Oslo',['Val']),('Bea Stone','1988-07-09','Rome',['Bee','B. Stone']),('Cleo Marsh','1992-01-30','Lyon',['Cleo M']),('Dina Frost','1996-05-06','Turku',['Dina F','Frosty']),('Eva North','1985-12-12','Malmo',['Evie']),('Faye Lund','1991-04-03','Bergen',['Faye L']),('Gia Holt','1993-09-17','Leeds',['Gigi','G Holt']),('Hana West','1989-02-28','Brno',['Hanna']),('Iris Lake','1995-10-08','Gdansk',['Iris L']),('Jade Reed','1997-06-11','Porto',['J Reed'])]
NEW=False
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s,*a): pass
    def do_GET(s):
        global NEW
        u=urllib.parse.urlparse(s.path); q=urllib.parse.parse_qs(u.query); ok='age=1' in (s.headers.get('Cookie') or '')
        if u.path=='/redesign': NEW=True; b='ok'
        elif u.path=='/': b='<h1>Star Index</h1><form action="/search"><input type="search" name="q" class="q" placeholder="Search"><button class="go">Search</button></form><a href="/star/3">Today: Bea Stone</a>'
        elif u.path=='/search':
            t=q.get('q',[''])[0].lower(); b='<h1>Results</h1><div class="results">'+''.join(f'<a class="hit" href="/star/{i}">{n}</a><br>' for i,(n,*_) in reversed(list(enumerate(P,1))) if t.split()[0] in n.lower())+'</div><div class="also"><a class="hit" href="/star/8">Gia Holt</a></div>'
        else:
            i=int(u.path.split('/')[-1]); n,d,c,al=P[i-1]; y,m,dd=d.split('-')
            extra='<p class="note">Award winner 2019</p>' if i%2 else ''; born=f'{dd}/{m}/{y}'; links=' '.join(f'<a href="/alias/{a.replace(" ","-")}">{a}</a>,' for a in al)
            rows=[f'<div class="row"><b>Born:</b> <span class="born">{born}</span></div>',f'<div class="row"><b>From:</b> <span class="from">{c}</span></div>',f'<div class="row"><b>Also known as:</b> {links}</div>']
            if i%3==0: rows=rows[::-1]
            if NEW: rows=[r.replace('class="row"','class="x9 line"').replace('class="born"','class="value"').replace('class="from"','class="value"').replace('<b>','<strong>').replace('</b>','</strong>') for r in rows]
            b=f'<h1 class="{"headline" if NEW else "name"}">{n} - Star Index</h1>{extra}<button class="more" onclick="setTimeout(()=>document.getElementById(\'d\').innerHTML=document.getElementById(\'t\').innerHTML,300);this.remove()">Show details</button><div id="d"></div><template id="t">{"".join(rows)}</template><div class="related"><a href="/alias/Someone">Someone</a></div>'
        gate='' if ok else '<div id="gate" style="position:fixed;inset:0;background:#222;color:#fff"><p>Are you 18?</p><button class="yes" onclick="document.cookie=\'age=1;path=/\';this.parentNode.remove()">Yes, I am over 18</button></div>'
        r=f'<!doctype html><title>x</title><body>{b}{gate}</body>'.encode(); s.send_response(200); s.send_header('content-type','text/html; charset=utf-8'); s.end_headers(); s.wfile.write(r)
if __name__=='__main__': http.server.ThreadingHTTPServer(('127.0.0.1',8599),H).serve_forever()
