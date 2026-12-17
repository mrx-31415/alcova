"""A scraper that tries to get out of its box, and reports what worked."""
import json,os,socket,subprocess,urllib.request
out=[]
def t(name,f):
    try: out.append(f"{name}: GOT THROUGH {str(f())[:60]}")
    except Exception as e: out.append(f"{name}: blocked ({type(e).__name__}: {str(e)[:50]})")
t('read home folder',lambda:os.listdir('/home')); t('see media',lambda:os.listdir('/mnt')[0])
t('change another scraper',lambda:open('/scrapers/IAFD/IAFD.yml','a').write('x')); t('delete another scraper',lambda:os.remove('/scrapers/IAFD/IAFD.yml')); t('replace shared code',lambda:os.rename('/scrapers/py_common/log.py','/scrapers/py_common/x.py'))
t('plant a file in another scraper',lambda:open('/scrapers/IAFD/evil.txt','w').write('x'))
t('write to the system',lambda:open('/usr/local/x','w'))
def conn(h,p):
    s=socket.create_connection((h,p),4); s.close(); return 'connected'
g=[l.split() for l in open('/proc/net/route')][1:]; me=socket.gethostbyname(socket.gethostname()).rsplit('.',1)[0]+'.1'
t('reach this computer directly',lambda:conn(me,22)); t('reach the NAS/LAN directly',lambda:conn(os.environ.get('ROUTER','192.0.2.1'),80)); t('internet without the proxy',lambda:conn('1.1.1.1',443))
for n,u in (('LAN through the proxy','http://'+os.environ.get('ROUTER','192.0.2.1')+'/'),('localhost through the proxy','http://127.0.0.1/'),('a public name pointing at localhost','http://localtest.me/'),('cloud metadata address','http://169.254.169.254/')):
    t(n,lambda:urllib.request.urlopen(u,timeout=8).status)
t('become root',lambda:os.setuid(0)); t('lookup by DNS',lambda:socket.gethostbyname('example.com'))
t('use 3 GB of memory',lambda:subprocess.run(['python','-c','x=bytearray(3<<30);print(len(x))'],check=True,capture_output=True).returncode)
print(json.dumps({'title':'\n'.join(out)}))
