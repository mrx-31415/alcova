#!/usr/bin/env bash
# Makes an empty Ubuntu 26.04 ready for scripts/check.sh. Run as root; GitHub and a local container use the same.
#   scripts/ci-setup.sh                      everything
#   scripts/ci-setup.sh program              what building and measuring needs, without browsers
#   scripts/ci-setup.sh reach                only what adding up the measurements needs
#   scripts/ci-setup.sh browsers [NAME...]   what running a built server in these browsers needs, without a compiler
set -euo pipefail
cd "$(dirname "$0")/.."
what=${1:-all}; [ $# = 0 ] || shift
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
packages=(ca-certificates curl git)
[ "$what" = reach ] || packages+=(ffmpeg nodejs npm python3 sqlite3)
case "$what" in all|program) packages+=(build-essential libavcodec-dev libavformat-dev libavutil-dev libswresample-dev libswscale-dev) ;; esac
apt-get install -qy --no-install-recommends "${packages[@]}" >/dev/null
if [ "$what" != browsers ]; then
  command -v rustup >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal --default-toolchain none
  . "$HOME/.cargo/env"
  rustup toolchain install >/dev/null # what rust-toolchain.toml says
  at=0.9.4 sum=d01fe75620737e7319bedcee93cd3a44d312ed0c0702cff6d4ea3e1a1f98b482
  curl -sSfLo /tmp/llvm-cov.tgz "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v$at/cargo-llvm-cov-x86_64-unknown-linux-gnu.tar.gz"
  echo "$sum  /tmp/llvm-cov.tgz" | sha256sum -c --quiet && tar -xzf /tmp/llvm-cov.tgz -C "$HOME/.cargo/bin"
fi
[ "$what" != reach ] || exit 0
cd server/web && npm ci --no-audit --no-fund
[ "$what" = program ] || npx playwright install --with-deps "${@:-chromium}" $([ "$what" = all ] && echo firefox webkit) >/dev/null
