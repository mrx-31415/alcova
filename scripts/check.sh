#!/usr/bin/env bash
# Every check a pull request has to pass, the same here and on GitHub. Needs cargo-llvm-cov, Node 22, ffmpeg and Python.
#   scripts/check.sh                 everything, one after another
#   scripts/check.sh quick           without the browsers and without measuring
#   scripts/check.sh PART [ARGS]     one part. GitHub runs them side by side: web, others, program, server, browsers, reach
#                                    and android, which the full run leaves out.
#                                    `program` goes before the last three, and `browsers` passes its arguments to Playwright.
set -euo pipefail
cd "$(dirname "$0")/.."
say() { printf '\n== %s\n' "$*"; }
modules() { [ -d server/web/node_modules ] || ( cd server/web && npm ci --no-audit --no-fund ); }
measured="$PWD/target/coverage"
# What the tests reach is written here, one file for each program that ran. cargo-llvm-cov looks for the name of the folder.
export LLVM_PROFILE_FILE="$measured/$(basename "$PWD")-${PART_NAME:-all}-%p-%m.profraw"

web() {
  say "Web app: types and unit tests"; modules
  ( cd server/web
    npx openapi-typescript ../../docs/v1/openapi.json -o node_modules/.api-types.d.ts >/dev/null
    cmp node_modules/.api-types.d.ts src/api-types.d.ts || { echo "src/api-types.d.ts is out of date: npm run types"; exit 1; }
    npm run -s check; npx vitest run --coverage )
  # A kind of client that has no machine on GitHub would go untried without anyone noticing.
  for c in $(sed -nE "s/^      \['([a-z-]+)', .*/\1/p" server/web/playwright.config.ts); do
    grep -qE -- "--project=$c[ \"]" .github/workflows/check.yml || { echo "$c is in playwright.config.ts but not in .github/workflows/check.yml"; exit 1; }
  done
}
pages() { say "Web app: build"; modules; ( cd server/web && npm run -s build >/dev/null ); }
others() {
  say "Server, for the other systems"
  # Only whether the code fits. The C parts are left out, as they would need those systems' own tools.
  for t in x86_64-pc-windows-gnu aarch64-apple-darwin; do
    rustup -q target add "$t" 2>/dev/null
    env ALCOVA_FFMPEG=none "CC_${t//-/_}=true" "CXX_${t//-/_}=true" "AR_${t//-/_}=true" CARGO_TARGET_DIR="$PWD/target/others" cargo check -q --target "$t" -p alcova
  done
}
# The server and its tests, both noting which lines they reach.
program() {
  pages; say "Server, measured: build"
  ( export CARGO_TARGET_DIR="$measured"
    mkdir -p "$measured"
    eval "$(cargo llvm-cov show-env --sh 2>/dev/null)"
    find "$measured" -maxdepth 1 -name '*.prof*' -delete
    # An older build of our own, such as from a cache, would be counted as code no test reaches.
    rm -rf "$measured"/debug/{deps,build,.fingerprint,incremental}/{,lib}alcova*
    cargo build -p alcova --bins --tests --message-format=json-render-diagnostics |
      python3 -c 'import json,sys; print(*{m["executable"] for m in map(json.loads, sys.stdin) if m.get("executable") and m["profile"]["test"]})' > "$measured/tests" )
}
server() { say "Server: tests"; ( cd server && "$(cat "$measured/tests")" "$@" ); }
browsers() { say "Every kind of client"; modules; ( cd server/web && ALCOVA="$measured/debug/alcova" npx playwright test "$@" ); }
reach() {
  say "How much of the server the tests reach"
  # Raise the floor when it has grown; never lower it to get a change through.
  ( export CARGO_TARGET_DIR="$measured"; eval "$(cargo llvm-cov show-env --sh 2>/dev/null)"
    cargo llvm-cov report -p alcova --ignore-filename-regex 'tests\.rs$' --fail-under-lines "$(cat scripts/coverage-floor)" )
}
# The apps for Android. On its own, as few changes touch them.
android() { say "Apps for Android"; ( cd android && ./gradlew --console=plain --no-daemon -Pkotlin.compiler.execution.strategy=in-process -q :core:testDebugUnitTest :shared:lintRelease :tv:lintRelease :phone:lintRelease :tv:assembleRelease :phone:assembleRelease ); }

case "${1:-}" in
  '') web; others; program; server; browsers; reach ;;
  quick) web; pages; others; say "Server"; cargo test -p alcova ;;
  web|others|program|server|browsers|reach|android) "$@" ;;
  *) sed -n '2,6s/^# \{0,1\}//p' "$0"; exit 2 ;;
esac
