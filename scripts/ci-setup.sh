#!/usr/bin/env bash
# Makes an Ubuntu 26.04 ready for scripts/check.sh: an empty one as root, or one of GitHub's, where most is there already.
#   scripts/ci-setup.sh                      everything
#   scripts/ci-setup.sh program              what building and measuring needs, without browsers
#   scripts/ci-setup.sh reach                only what adding up the measurements needs
#   scripts/ci-setup.sh browsers [NAME...]   what running a built server needs, without a compiler, and these browsers
#   scripts/ci-setup.sh packages             installs nothing, and puts all of Ubuntu's packages for the above in ~/.kept-packages
# Where that folder is there already, they come from it, so that a slow package server doesn't stop a check.
set -euo pipefail
cd "$(dirname "$0")/.."
what=${1:-all}; [ $# = 0 ] || shift
export DEBIAN_FRONTEND=noninteractive
root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo -E "$@"; fi; }
packages=(ca-certificates curl git)
[ "$what" = reach ] || packages+=(ffmpeg python3 sqlite3)
[ "$what" = reach ] || command -v node >/dev/null || packages+=(nodejs npm)
case "$what" in all|program|packages) packages+=(build-essential libavcodec-dev libavformat-dev libavutil-dev libswresample-dev libswscale-dev) ;; esac
kept=$HOME/.kept-packages lists=/var/lib/apt/lists debs=/var/cache/apt/archives
missing=(); for p in "${packages[@]}"; do dpkg -s "$p" >/dev/null 2>&1 || missing+=("$p"); done
# GitHub's package servers sometimes stop in the middle of a download. That is noticed and tried again, also by Playwright below.
[ -z "${GITHUB_ACTIONS:-}" ] || printf 'Acquire::Retries "5";\nAcquire::http::Timeout "20";\nAcquire::https::Timeout "20";\n' | root tee /etc/apt/apt.conf.d/99-patient >/dev/null
fetched() { for _ in 1 2 3; do ! root timeout -k 10 "$@" || return 0; echo "Trying again: ${*:2}" >&2; done; return 1; }
browsers_need() { (cd server/web && npx playwright install-deps --dry-run "$@" 2>/dev/null | sed -n 's/^  \([a-z0-9]\)/\1/p') || true; }
if [ "$what" = packages ]; then
  fetched 120 apt-get update -q
  (cd server/web && npm ci --no-audit --no-fund >/dev/null)
  mapfile -t more < <(browsers_need chromium firefox webkit)
  [ ${#more[@]} != 0 ] || { echo "Playwright doesn't say what its browsers need" >&2; exit 1; }
  root apt-get clean
  fetched 600 apt-get install -qy --download-only --no-install-recommends "${missing[@]}" "${more[@]}" >/dev/null
  rm -rf "$kept"; mkdir -p "$kept/debs"; cp $debs/*.deb "$kept/debs/"
  root tar -cf - --exclude=lock --exclude=partial --exclude=auxfiles -C $lists . | gzip > "$kept/lists.tgz"
  du -sh "$kept"; exit
fi
# With the lists they were chosen from, apt finds that they are all there, and still checks each of them.
if [ -f "$kept/lists.tgz" ]; then
  root tar -xzf "$kept/lists.tgz" -C $lists --no-same-owner && root cp "$kept"/debs/*.deb $debs/ || rm -rf "$kept"
fi
# From what was kept, or not at all: then it is downloaded as if nothing was.
from_kept() {
  [ -f "$kept/lists.tgz" ] || return 1
  if root apt-get install -qy --no-download --no-install-recommends "$@" >/dev/null; then echo "$# packages came from those that were kept"; return; fi
  echo "What was kept doesn't fit, so it is downloaded" >&2; rm -rf "$kept"; return 1
}
if [ ${#missing[@]} != 0 ] && ! from_kept "${missing[@]}"; then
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
[ $# != 0 ] || exit 0
cd ../..; mapfile -t more < <([ ! -f "$kept/lists.tgz" ] || browsers_need "$@")
if [ ${#more[@]} != 0 ] && from_kept "${more[@]}"; then with=(); else with=(--with-deps); fi
cd server/web && npx playwright install "${with[@]}" "$@" >/dev/null
