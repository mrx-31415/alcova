#!/usr/bin/env bash
# Every check a pull request has to pass, the same here and on GitHub. Needs cargo-llvm-cov, Node 22, ffmpeg and Python.
#   scripts/check.sh          everything
#   scripts/check.sh quick    without the browsers and without measuring
set -euo pipefail
cd "$(dirname "$0")/.."
say() { printf '\n== %s\n' "$*"; }

say "Web app: types, unit tests, build"
( cd server/web
  [ -d node_modules ] || npm ci --no-audit --no-fund
  npx openapi-typescript ../../docs/v1/openapi.json -o node_modules/.api-types.d.ts >/dev/null
  cmp node_modules/.api-types.d.ts src/api-types.d.ts || { echo "src/api-types.d.ts is out of date: npm run types"; exit 1; }
  npm run -s check; npx vitest run --coverage; npm run -s build >/dev/null )

if [ "${1:-}" = quick ]; then say "Server"; exec cargo test -p alcova; fi

say "Server, measured"
export CARGO_TARGET_DIR="$PWD/target/coverage"
mkdir -p "$CARGO_TARGET_DIR"
eval "$(cargo llvm-cov show-env --sh 2>/dev/null)"
find "$CARGO_TARGET_DIR" -maxdepth 1 -name '*.prof*' -delete
cargo test -p alcova
cargo build -p alcova

say "Every kind of client"
( cd server/web && ALCOVA="$CARGO_TARGET_DIR/debug/alcova" npx playwright test )

say "How much of the server the tests reach"
# Raise the floor when it has grown; never lower it to get a change through.
cargo llvm-cov report -p alcova --ignore-filename-regex 'tests\.rs$' --fail-under-lines "$(cat scripts/coverage-floor)"
