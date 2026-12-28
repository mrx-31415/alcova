#!/usr/bin/env bash
# Makes an Ubuntu 26.04 ready for scripts/check.sh: an empty one as root, or one of GitHub's, where most is there already.
#   scripts/ci-setup.sh                      everything
#   scripts/ci-setup.sh program              what building and measuring needs, without browsers
#   scripts/ci-setup.sh reach                only what adding up the measurements needs
#   scripts/ci-setup.sh browsers [NAME...]   what running a built server needs, without a compiler, and these browsers
set -euo pipefail
cd "$(dirname "$0")/.."
what=${1:-all}; [ $# = 0 ] || shift
export DEBIAN_FRONTEND=noninteractive
root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo -E "$@"; fi; }
packages=(ca-certificates curl git)
[ "$what" = reach ] || packages+=(ffmpeg python3 sqlite3)
[ "$what" = reach ] || command -v node >/dev/null || packages+=(nodejs npm)
case "$what" in all|program) packages+=(build-essential libavcodec-dev libavformat-dev libavutil-dev libswresample-dev libswscale-dev) ;; esac
missing=(); for p in "${packages[@]}"; do dpkg -s "$p" >/dev/null 2>&1 || missing+=("$p"); done
# GitHub's package servers sometimes stop in the middle of a download. That is noticed and tried again, also by Playwright below.
[ -z "${GITHUB_ACTIONS:-}" ] || printf 'Acquire::Retries "5";\nAcquire::http::Timeout "20";\nAcquire::https::Timeout "20";\n' | root tee /etc/apt/apt.conf.d/99-patient >/dev/null
fetched() { for _ in 1 2 3; do ! root timeout -k 10 "$@" || return 0; echo "Trying again: ${*:2}" >&2; done; return 1; }
if [ ${#missing[@]} != 0 ]; then
  fetched 120 apt-get update -q
  # Only the download may be cut short, never the installing.
  fetched 240 apt-get install -qy --download-only --no-install-recommends "${missing[@]}" >/dev/null
  root apt-get install -qy --no-install-recommends "${missing[@]}" >/dev/null
fi
if [ "$what" != browsers ]; then
  command -v rustup >/dev/null || curl -sSf https://sh.rustup.rs | sh -s -- -qy --profile minimal --default-toolchain none
  [ ! -f "$HOME/.cargo/env" ] || . "$HOME/.cargo/env"
  rustup toolchain install >/dev/null # what rust-toolchain.toml says
  at=0.9.4 sum=d01fe75620737e7319bedcee93cd3a44d312ed0c0702cff6d4ea3e1a1f98b482
  curl -sSfLo /tmp/llvm-cov.tgz "https://github.com/taiki-e/cargo-llvm-cov/releases/download/v$at/cargo-llvm-cov-x86_64-unknown-linux-gnu.tar.gz"
  echo "$sum  /tmp/llvm-cov.tgz" | sha256sum -c --quiet && tar -xzf /tmp/llvm-cov.tgz -C "$HOME/.cargo/bin"
fi
[ "$what" != reach ] || exit 0
cd server/web && npm ci --no-audit --no-fund
[ "$what" != all ] || set -- chromium firefox webkit
[ $# = 0 ] || npx playwright install --with-deps "$@" >/dev/null
