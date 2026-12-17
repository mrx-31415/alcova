#!/usr/bin/env bash
# Builds the parts of ffmpeg Alcova needs, to be put inside the program: scripts/ffmpeg.sh FOLDER
# Then: ALCOVA_FFMPEG=FOLDER cargo build --release -p alcova
# With TARGET=windows it builds for Windows, which needs mingw-w64. Dockerfile.windows does that.
# Every version is fixed here, also because these licences ask that people can build the same again.
set -euo pipefail
mkdir -p "$1"; to=$(cd "$1" && pwd); work=$(mktemp -d); trap 'rm -rf "$work"' EXIT; cd "$work"
jobs=-j$(getconf _NPROCESSORS_ONLN)
export PKG_CONFIG_PATH=$to/lib/pkgconfig PKG_CONFIG_LIBDIR=$to/lib/pkgconfig
sum() { if command -v shasum >/dev/null; then shasum -a 256 "$1"; else sha256sum "$1"; fi | cut -c1-64; }
get() { curl -sSfL --retry 5 -o "$1" "$2"; [ "$(sum "$1")" = "$3" ] || { echo "$2 isn't the file it should be"; exit 1; }; tar -xJf "$1"; }
commit() { git init -q "$1"; git -C "$1" fetch -q --depth 1 "$2" "$3"; git -C "$1" -c advice.detachedHead=false checkout -q FETCH_HEAD; }
windows=; cross=; meson=()
if [ "${TARGET:-}" = windows ]; then
  windows=1 cross=x86_64-w64-mingw32-
  cat > cross.ini <<INI
[binaries]
c = '${cross}gcc'
ar = '${cross}ar'
strip = '${cross}strip'
windres = '${cross}windres'
[host_machine]
system = 'windows'
cpu_family = 'x86_64'
cpu = 'x86_64'
endian = 'little'
INI
  meson=(--cross-file "$work/cross.ini")
fi
quiet() { "$@" >log 2>&1 || { tail -40 log; exit 1; }; }

get zlib.tar.xz https://github.com/madler/zlib/releases/download/v1.4/zlib-1.4.tar.xz 4f11c512053d7bab8d9e9b89bde3575add3e4c50a383b42ef6cb837035fc5a7c
( cd zlib-1.4
  if [ $windows ]; then quiet make "$jobs" -f win32/Makefile.gcc PREFIX=$cross install INCLUDE_PATH="$to/include" LIBRARY_PATH="$to/lib" BINARY_PATH="$to/bin"
  else CFLAGS="-O3 -fPIC" quiet ./configure --static --prefix="$to"; quiet make "$jobs" install; fi )
commit x264 https://code.videolan.org/videolan/x264.git b35605ace3ddf7c1a5d67a2eb553f034aef41d55
( cd x264; quiet ./configure --prefix="$to" --enable-static --enable-pic --disable-cli --disable-opencl ${windows:+--host=x86_64-w64-mingw32 --cross-prefix=$cross}; quiet make "$jobs"; quiet make install )
commit dav1d https://code.videolan.org/videolan/dav1d.git 0218c8dd014e7aafe0e96c62a8fcb32eb67b5ac7 # 1.5.5
( cd dav1d; quiet meson setup b ${meson[@]+"${meson[@]}"} --prefix="$to" --libdir=lib --buildtype=release --default-library=static -Denable_tools=false -Denable_tests=false; quiet ninja -C b install )
get ffmpeg.tar.xz https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz 8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac
# Every format can be read, as nobody knows what is in a library. Only what browsers want can be written, and nothing reaches the network.
( cd ffmpeg-8.1.4; quiet ./configure --prefix="$to" --enable-gpl --enable-version3 --enable-static --disable-shared --enable-pic --pkg-config-flags=--static --pkg-config=pkg-config ${windows:+--arch=x86_64 --target-os=mingw32 --cross-prefix=$cross} \
    --extra-cflags="-I$to/include" --extra-ldflags="-L$to/lib" --disable-autodetect --enable-zlib --enable-libx264 --enable-libdav1d \
    --disable-programs --disable-doc --disable-debug --disable-network --disable-avdevice --disable-avfilter \
    --disable-encoders --enable-encoder=libx264,aac --disable-protocols --enable-protocol=file,pipe
  quiet make "$jobs"; quiet make install )
