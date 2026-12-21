#!/bin/sh
# Makes the plugin runnable: its own Python environment, and the four models, each checked against its hash.
# MODELS_FROM=DIR takes the files from a folder instead of downloading them.
set -eu
cd "$(dirname "$0")"
[ -x venv/bin/python ] || python3 -m venv venv
venv/bin/pip install -q -r requirements.txt
# Without ffmpeg on the system, as on a fresh worker machine, a static one from PyPI goes into the environment.
if ! command -v ffmpeg >/dev/null 2>&1 && [ ! -x venv/bin/ffmpeg ]; then
  venv/bin/pip install -q imageio-ffmpeg
  ln -sf "$(venv/bin/python -c 'import imageio_ffmpeg; print(imageio_ffmpeg.get_ffmpeg_exe())')" venv/bin/ffmpeg
fi
mkdir -p models
grep -v '^#' models.txt | while read -r file sum url _; do
  if [ ! -f "models/$file" ]; then
    if [ -n "${MODELS_FROM:-}" ]; then cp "$MODELS_FROM/$file" "models/$file.part"; else curl -fsSL -o "models/$file.part" "$url"; fi
    echo "$sum  models/$file.part" | sha256sum -c --quiet
    mv "models/$file.part" "models/$file"
  fi
done
echo "ready: copy or link this folder to data/plugins/moving-portraits/"
