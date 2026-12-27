#!/bin/sh
# Sets this computer up as a worker machine for an Alcova server. Alcova made it for one machine: the code in it
# works once and for ten minutes. Everything goes into one folder of this user's; nothing needs root.
set -eu
SERVER='@SERVER@'
CODE='@CODE@'
home="${ALCOVA_WORKER_HOME:-${XDG_DATA_HOME:-$HOME/.local/share}/alcova-worker}"
os=$(uname -s | tr 'A-Z' 'a-z')
arch=$(uname -m)
case "$arch" in arm64) arch=aarch64 ;; amd64) arch=x86_64 ;; esac
case "$os" in
  linux) ;;
  darwin)
    os=macos
    # A terminal that runs as if on an Intel Mac says so, also on Apple's own chips.
    if [ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ]; then arch=aarch64; fi
    if [ "$arch" != aarch64 ]; then echo "Alcova needs a Mac with an Apple chip." >&2; exit 1; fi ;;
  *) echo "There is no Alcova for $os. On Windows, use the line for Windows." >&2; exit 1 ;;
esac
if [ -f "$home/worker.json" ] && [ -z "${ALCOVA_WORKER_REPLACE:-}" ] && ! grep -qF "\"$SERVER\"" "$home/worker.json"; then
  echo "This computer already works for another Alcova. Nothing was changed." >&2
  echo "To have it work for this one instead, run the setup line with ALCOVA_WORKER_REPLACE=1 before the last word: … | ALCOVA_WORKER_REPLACE=1 sh" >&2
  exit 1
fi
mkdir -p "$home"
echo "Fetching the worker program from $SERVER"
curl -fsSL -o "$home/alcova.part" "$SERVER/api/v1/work/program?code=$CODE&os=$os&arch=$arch" || {
  echo "Alcova couldn't hand out its program for $os $arch. Its log says why, under Settings." >&2
  exit 1
}
chmod 755 "$home/alcova.part"
mv -f "$home/alcova.part" "$home/alcova"
# Plugins in Python are set up with uv, which brings the Python each asks for without touching the system's.
if [ ! -x "$home/uv/uv" ]; then
  echo "Fetching uv, for plugins in Python"
  curl -fsSL https://astral.sh/uv/install.sh | env UV_UNMANAGED_INSTALL="$home/uv" UV_PRINT_QUIET=1 sh
fi
exec "$home/alcova" worker join "$SERVER" "$CODE"
