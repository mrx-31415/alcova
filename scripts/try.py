#!/usr/bin/env python3
"""Does a built program really work here? python3 scripts/try.py PROGRAM [FOLDER]
It moves the made-up library, starts, is set up, plays and converts video, and stops. Works on Linux, Mac and Windows.
Needs Python and ffmpeg, which only make the library: the program has to bring its own."""
import http.cookiejar, json, os, re, shutil, signal, socket, subprocess, sys, tempfile, time, urllib.request as u
program = os.path.abspath(sys.argv[1])
folder = os.path.abspath(sys.argv[2]) if len(sys.argv) > 2 else tempfile.mkdtemp()
here = os.path.dirname(os.path.abspath(__file__))
lib = os.path.join(folder, 'lib')
subprocess.run([sys.executable, os.path.join(here, '../server/fixtures/library.py'), program, lib], check=True, stdout=subprocess.DEVNULL)
with socket.socket() as s: s.bind(('127.0.0.1', 0)); port = s.getsockname()[1]
at = f'http://127.0.0.1:{port}'
windows = os.name == 'nt'
log = open(os.path.join(folder, 'log'), 'w+')
server = subprocess.Popen([program, '--data', os.path.join(lib, 'data'), 'serve', '--listen', f'127.0.0.1:{port}'], stdout=log, stderr=subprocess.STDOUT, creationflags=subprocess.CREATE_NEW_PROCESS_GROUP if windows else 0)
said = lambda: open(log.name).read()
web = u.build_opener(u.ProxyHandler({}), u.HTTPCookieProcessor(http.cookiejar.CookieJar()))
def ask(path, body=None):
    r = u.Request(at + path, json.dumps(body).encode() if body is not None else None, {'content-type': 'application/json', 'origin': at})
    return web.open(r, timeout=60).read()
try:
    for i in range(120):
        try: status = json.loads(ask('/api/v1/status')); break
        except OSError: time.sleep(.25)
    else: sys.exit('it never answered')
    ask('/api/v1/setup', {'code': re.search(r'#/setup/(\S+)', said())[1], 'name': 'Robin', 'password': 'made-up password'})
    scenes = json.loads(ask('/api/v1/scenes/query', {}))
    assert scenes['total'] == 150, scenes['total']
    assert b'<script' in ask('/') and b'<script' in ask('/api'), 'the web app is missing'
    assert ask(f"/api/v1/pictures/{scenes['items'][0]['cover']}?w=480")[8:12] == b'WEBP', 'a cover'
    for scene, how in ((1, 'direct'), (2, 'audio'), (3, 'convert')):
        p = json.loads(ask(f'/api/v1/scenes/{scene}/playback', {}))
        video = ask(p['url'] + ('' if how == 'direct' else '?start=0'))
        assert p['how'] == how and len(video) > 100_000 and b'ftyp' in video[:64], (scene, p['how'], len(video))
        # What comes out has to be a whole video, and not only look like one.
        one = os.path.join(folder, 'one.mp4')
        with open(one, 'wb') as f: f.write(video)
        seen = subprocess.run(['ffprobe', '-v', 'error', '-count_frames', '-show_entries', 'stream=codec_name,nb_read_frames', '-of', 'json', one], capture_output=True, text=True)
        streams = {x['codec_name']: int(x['nb_read_frames']) for x in json.loads(seen.stdout)['streams']}
        # 24 seconds of 24 pictures, and of sound in pieces of 1024.
        assert not seen.stderr.strip() and abs(streams['h264'] - 576) <= 2 and streams['aac'] > 950, (scene, streams, seen.stderr[-500:])
    # A folder with a new video: found, read, and given pictures, all without an ffmpeg beside it.
    library = json.loads(ask('/api/v1/libraries'))[0]['id']
    ask(f'/api/v1/libraries/{library}/folders', {'path': os.path.join(lib, 'more')})
    for i in range(240):
        new = json.loads(ask('/api/v1/scenes/query', {'q': 'fresh start'}))['items']
        if new and new[0]['cover'] and new[0]['has_preview']: break
        time.sleep(.5)
    else: sys.exit(f"the new video didn't get its pictures: {new} {ask('/api/v1/jobs')}")
    one = os.path.join(folder, 'preview.mp4')
    with open(one, 'wb') as f: f.write(ask(f"/api/v1/scenes/{new[0]['id']}/preview"))
    long = float(subprocess.run(['ffprobe', '-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', one], capture_output=True, text=True, check=True).stdout)
    assert abs(long - 9) < .5 and ask(f"/api/v1/scenes/{new[0]['id']}/sprites")[:2] == b'\xff\xd8', long
    t = time.time()
    server.send_signal(signal.CTRL_BREAK_EVENT if windows else signal.SIGTERM)
    code = server.wait(10)
    assert code == 0 and time.time() - t < 8, f'stopping gave {code} after {time.time() - t:.0f} s'
except BaseException:
    print(said(), file=sys.stderr); raise
finally:
    if server.poll() is None: server.kill()
    log.close()
    if len(sys.argv) < 3: shutil.rmtree(folder, ignore_errors=True)
print('It works: version', status['version'])
