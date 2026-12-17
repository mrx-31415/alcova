"""Talks to a running test server: PORT and DATA choose which."""
import json,urllib.request,time,os
P=os.environ.get('PORT','8591'); D=os.environ.get('DATA','data/big'); T=open(D+'/token').read().strip()
def call(p,b=None):
    r=urllib.request.Request(f'http://127.0.0.1:{P}/api/v1'+p,None if b is None else json.dumps(b).encode(),{'Authorization':'Bearer '+T,'Content-Type':'application/json'})
    t=time.perf_counter()
    try: raw=urllib.request.urlopen(r,timeout=120).read()
    except urllib.error.HTTPError as e: raise SystemExit(f'{p}: {e.code} {e.read().decode()[:300]}')
    return json.loads(raw) if raw else None,(time.perf_counter()-t)*1000
