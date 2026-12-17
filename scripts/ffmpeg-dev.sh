#!/bin/sh
# Unpacks the ffmpeg headers matching the installed libraries into .ffmpeg-dev/, without installing
# anything or needing root. Not needed if the libav*-dev packages are installed.
set -eu
cd "$(dirname "$0")/.."
rm -rf .ffmpeg-dev && mkdir -p .ffmpeg-dev/deb .ffmpeg-dev/lib
(cd .ffmpeg-dev/deb && apt-get download libavformat-dev libavcodec-dev libavutil-dev libswscale-dev libswresample-dev >/dev/null)
for d in .ffmpeg-dev/deb/*.deb; do dpkg-deb -x "$d" .ffmpeg-dev/root; done
mv .ffmpeg-dev/root/usr/include/* .ffmpeg-dev/include 2>/dev/null || { mkdir -p .ffmpeg-dev/include; mv .ffmpeg-dev/root/usr/include/* .ffmpeg-dev/include/; }
for l in avformat avcodec avutil swscale swresample; do
  ln -s "$(ldconfig -p | awk -v n="lib$l.so" 'index($1, n) == 1 { print $NF; exit }')" ".ffmpeg-dev/lib/lib$l.so"
done
rm -rf .ffmpeg-dev/deb .ffmpeg-dev/root
