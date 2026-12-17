#!/usr/bin/env bash
# Does a built image really work? scripts/image-check.sh IMAGE
# It moves the made-up library, starts, is set up, and converts a video. Needs Docker, ffmpeg and Python.
set -euo pipefail
image=$1; here=$(cd "$(dirname "$0")/.." && pwd); dir=$(mktemp -d); name=alcova-image-check-$$
trap 'docker rm -f "$name" >/dev/null 2>&1 || true; rm -rf "$dir"' EXIT
run=(docker run --user "$(id -u):$(id -g)" -v "$dir:$dir" --memory 2g)
# The library script starts a program; here that program is the image.
printf '#!/bin/sh\nexec %s --rm %s "$@"\n' "${run[*]}" "$image" > "$dir/alcova"; chmod +x "$dir/alcova"
python3 "$here/server/fixtures/library.py" "$dir/alcova" "$dir/lib" >/dev/null
"${run[@]}" -d --name "$name" -p 127.0.0.1::8600 "$image" --data "$dir/lib/data" serve --listen 0.0.0.0:8600 >/dev/null
python3 - "http://$(docker port "$name" 8600 | head -1)" "$name" <<'P'
import http.cookiejar, json, re, subprocess, sys, time, urllib.request as u
at, name = sys.argv[1:]
web = u.build_opener(u.HTTPCookieProcessor(http.cookiejar.CookieJar()))
def ask(path, body=None):
    r = u.Request(at + path, json.dumps(body).encode() if body is not None else None, {'content-type': 'application/json', 'origin': at})
    return web.open(r, timeout=30).read()
for i in range(40):
    try: status = json.loads(ask('/api/v1/status')); break
    except OSError: time.sleep(.5)
else: sys.exit('it never answered:\n' + subprocess.run(['docker', 'logs', name], capture_output=True, text=True).stderr)
log = subprocess.run(['docker', 'logs', name], capture_output=True, text=True).stdout
ask('/api/v1/setup', {'code': re.search(r'#/setup/(\S+)', log)[1], 'name': 'Robin', 'password': 'made-up password'})
assert json.loads(ask('/api/v1/scenes/query', {}))['total'] == 150
assert b'<script' in ask('/') and b'<script' in ask('/api'), 'the web app is missing'
for scene, how in ((1, 'direct'), (2, 'audio'), (3, 'convert')):
    p = json.loads(ask(f'/api/v1/scenes/{scene}/playback', {}))
    video = ask(p['url'] + ('' if how == 'direct' else '?start=0'))
    assert p['how'] == how and len(video) > 100_000 and b'ftyp' in video[:64], (scene, p['how'], len(video))
print('The image works: version', status['version'])
P
start=$(date +%s); docker stop -t 10 "$name" >/dev/null; [ $(($(date +%s) - start)) -lt 8 ] || { echo "It doesn't stop when asked to"; exit 1; }
