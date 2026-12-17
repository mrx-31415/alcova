#!/usr/bin/env bash
# Makes an empty Ubuntu 26.04 ready for scripts/check.sh. Run as root; GitHub and a local container use the same.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEBIAN_FRONTEND=noninteractive
apt-get update -q
apt-get install -qy --no-install-recommends build-essential ca-certificates curl ffmpeg git nodejs npm python3 sqlite3 \
  libavcodec-dev libavformat-dev libavutil-dev libswresample-dev libswscale-dev >/dev/null
command -v rustup >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install >/dev/null # what rust-toolchain.toml says
at=0.9.4 sum=d01fe75620737e7319bedcee93cd3a44d312ed0c0702cff6d4ea3e1a1f98b482
curl -sSfLo /tmp/llvm-cov.tgz "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v$at/cargo-llvm-cov-x86_64-unknown-linux-gnu.tar.gz"
echo "$sum  /tmp/llvm-cov.tgz" | sha256sum -c --quiet && tar -xzf /tmp/llvm-cov.tgz -C "$HOME/.cargo/bin"
cd server/web && npm ci --no-audit --no-fund && npx playwright install --with-deps chromium firefox webkit >/dev/null
