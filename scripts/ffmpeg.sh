#!/usr/bin/env bash
# Builds the parts of ffmpeg Alcova needs, to be put inside the program: scripts/ffmpeg.sh FOLDER
# Then: ALCOVA_FFMPEG=FOLDER cargo build --release -p alcova
# Every version is fixed here, also because these licences ask that people can build the same again.
set -euo pipefail
mkdir -p "$1"; to=$(cd "$1" && pwd); work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; cd "$work"
jobs=-j$(getconf _NPROCESSORS_ONLN)
export PKG_CONFIG_PATH=$to/lib/pkgconfig PKG_CONFIG_LIBDIR=$to/lib/pkgconfig
sum() { if command -v sha256sum >/dev/null; then sha256sum -c --quiet; else shasum -a 256 -c --quiet; fi; }
get() { curl -sSfL --retry 5 -o "$1" "$2"; echo "$3  $1" | sum; tar -xJf "$1"; }
commit() { git init -q "$1"; git -C "$1" fetch -q --depth 1 "$2" "$3"; git -C "$1" -c advice.detachedHead=false checkout -q FETCH_HEAD; }
quiet() { "$@" >log 2>&1 || { tail -40 log; exit 1; }; }

get zlib.tar.xz https://github.com/madler/zlib/releases/download/v1.4/zlib-1.4.tar.xz 4f11c512053d7bab8d9e9b89bde3575add3e4c50a383b42ef6cb837035fc5a7c
( cd zlib-1.4; CFLAGS="-O3 -fPIC" quiet ./configure --static --prefix="$to"; quiet make "$jobs" install )
commit x264 https://code.videolan.org/videolan/x264.git b35605ace3ddf7c1a5d67a2eb553f034aef41d55
( cd x264; quiet ./configure --prefix="$to" --enable-static --enable-pic --disable-cli --disable-opencl; quiet make "$jobs"; quiet make install )
commit dav1d https://code.videolan.org/videolan/dav1d.git 0218c8dd014e7aafe0e96c62a8fcb32eb67b5ac7 # 1.5.5
( cd dav1d; quiet meson setup b --prefix="$to" --libdir=lib --buildtype=release --default-library=static -Denable_tools=false -Denable_tests=false; quiet ninja -C b install )
get ffmpeg.tar.xz https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz 8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
# Every format can be read, as nobody knows what is in a library. Only what browsers want can be written, and nothing reaches the network.
( cd ffmpeg-8.1.4; quiet ./configure --prefix="$to" --enable-gpl --enable-version3 --enable-static --disable-shared --enable-pic --pkg-config-flags=--static \
    --extra-cflags="-I$to/include" --extra-ldflags="-L$to/lib" --disable-autodetect --enable-zlib --enable-libx264 --enable-libdav1d \
    --disable-programs --disable-doc --disable-debug --disable-network --disable-avdevice --disable-avfilter \
    --disable-encoders --enable-encoder=libx264,aac --disable-protocols --enable-protocol=file,pipe
  quiet make "$jobs"; quiet make install )
