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

say "Server, for the other systems"
# Only whether the code fits. The C parts are left out, as they would need those systems' own tools.
for t in x86_64-pc-windows-gnu aarch64-apple-darwin; do
  rustup -q target add "$t" 2>/dev/null
  env ALCOVA_FFMPEG=none "CC_${t//-/_}=true" "CXX_${t//-/_}=true" "AR_${t//-/_}=true" CARGO_TARGET_DIR="$PWD/target/others" cargo check -q --target "$t" -p alcova
done

if [ "${1:-}" = quick ]; then say "Server"; exec cargo test -p alcova; fi

say "Server, measured"
export CARGO_TARGET_DIR="$PWD/target/coverage"
mkdir -p "$CARGO_TARGET_DIR"
eval "$(cargo llvm-cov show-env --sh 2>/dev/null)"
find "$CARGO_TARGET_DIR" -maxdepth 1 -name '*.prof*' -delete
# An older build of our own, such as from a cache, would be counted as code no test reaches.
rm -rf "$CARGO_TARGET_DIR"/debug/{deps,build,.fingerprint,incremental}/{,lib}alcova*
cargo test -p alcova
cargo build -p alcova

say "Every kind of client"
( cd server/web && ALCOVA="$CARGO_TARGET_DIR/debug/alcova" npx playwright test )

say "How much of the server the tests reach"
# Raise the floor when it has grown; never lower it to get a change through.
cargo llvm-cov report -p alcova --ignore-filename-regex 'tests\.rs$' --fail-under-lines "$(cat scripts/coverage-floor)"
