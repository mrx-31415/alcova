#!/bin/sh
# Sets this computer up as a worker machine for an Alcova server. Alcova made it for one machine: the code in it
# works once and for ten minutes. Everything goes into one folder of this user's; nothing needs root.
set -eu
SERVER='@SERVER@'
CODE='@CODE@'
home="${XDG_DATA_HOME:-$HOME/.local/share}/alcova-worker"
os=$(uname -s | tr 'A-Z' 'a-z')
arch=$(uname -m)
case "$arch" in arm64) arch=aarch64 ;; amd64) arch=x86_64 ;; esac
if [ "$os" != linux ]; then
  echo "This sets up Linux machines; $os isn't done yet." >&2
  exit 1
fi
mkdir -p "$home"
echo "Fetching the worker program from $SERVER"
curl -fsSL -o "$home/alcova.part" "$SERVER/api/v1/work/program?code=$CODE&os=$os&arch=$arch"
chmod 755 "$home/alcova.part"
mv -f "$home/alcova.part" "$home/alcova"
# Plugins in Python are set up with uv, which brings the Python each asks for without touching the system's.
if [ ! -x "$home/uv/uv" ]; then
  echo "Fetching uv, for plugins in Python"
  curl -fsSL https://astral.sh/uv/install.sh | env UV_UNMANAGED_INSTALL="$home/uv" UV_PRINT_QUIET=1 sh
fi
exec "$home/alcova" worker join "$SERVER" "$CODE"
