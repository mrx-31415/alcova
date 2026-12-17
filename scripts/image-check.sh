#!/usr/bin/env bash
# Does a built image really work? scripts/image-check.sh IMAGE. Needs Docker, ffmpeg and Python.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd); dir=$(mktemp -d); trap 'rm -rf "$dir"' EXIT
# scripts/try.py starts a program; here that program is the image.
printf '#!/bin/sh\nexec docker run --rm --init --network host --memory 2g --user "$(id -u):$(id -g)" -v "%s:%s" "%s" "$@"\n' "$dir" "$dir" "$1" > "$dir/alcova"
chmod +x "$dir/alcova"
python3 "$here/try.py" "$dir/alcova" "$dir/try"
