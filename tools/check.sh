#!/usr/bin/env bash
# The checks for a change, in one call:
#   bash tools/check.sh [--exe] [--all] [--no-rust] [--no-js] [node test name …]
#   (default)  the format, cargo test, then the Node tests, 8 at a time (with names: only the files whose name holds one)
#   --exe      builds target/fast/rondell.exe first, to try the change by hand (tools/live.ps1 start)
#   --all      what a pull request needs: the format, Clippy, the release build, both test suites, the light build, the docs
#              (tools/check-docs.js), the crates' licences and known vulnerabilities (cargo deny) and llama.cpp's own
#              advisories (warnings only)
# One line per stage, STAGE OK|FAILED <s>s, with the first errors; full logs in target/check-*.log. Exit 1 when one fails.
root=$(cd "$(dirname "$0")/.." && pwd) || exit 1
exe=0 all=0 rust=1 js=1 names=()
for a in "$@"; do
  case "$a" in
    --exe) exe=1 ;;
    --all) all=1 ;;
    --no-rust) rust=0 ;;
    --no-js) js=0 ;;
    -*) sed -n 2,9p "$0"; exit 1 ;;
    *) names+=("$a") ;;
  esac
done
(( all )) && names=()
fail=0
logs="$root/target"
mkdir -p "$logs"
cd "$root" || exit 1

# Below-normal priority, so that the PC stays usable; what this shell starts inherits it
[ -r /proc/$$/winpid ] && powershell.exe -NoProfile -Command "(Get-Process -Id $(cat /proc/$$/winpid)).PriorityClass='BelowNormal'" >/dev/null 2>&1

# stage <name> <command…>: one line, then the first errors when it fails
stage() {
  local name=$1 log="$logs/check-${1// /-}.log" t=$SECONDS rc secs passed
  shift
  "$@" >"$log" 2>&1
  rc=$? secs=$((SECONDS - t))
  if (( rc == 0 )); then
    passed=$(grep -o '[0-9]* passed' "$log" | awk '{s+=$1} END {if (s) print " " s " passed"}')
    echo "$name OK ${secs}s$passed"
  else
    fail=1
    echo "$name FAILED ${secs}s (log: $log)"
    { grep -E '(^|: )error(\[[A-Za-z0-9-]+\])?:|^test .* FAILED$|panicked at|^failures:$|^    [a-z_:]+$|^test result: FAILED' "$log" \
      || tail -20 "$log"; } | head -30 | sed 's/^/  /'
  fi
}

if (( rust )); then
  stage "FORMAT" cargo fmt --check
  (( all )) && stage "CLIPPY" cargo clippy --locked --all-targets --message-format=short -- -D warnings
  (( all )) && stage "BUILD release" cargo build --locked --release --message-format=short
  (( exe )) && stage "BUILD fast" cargo build --profile fast --message-format=short
  stage "TEST" cargo test --message-format=short
  (( all )) && stage "CLIPPY light" cargo clippy --locked --all-targets --no-default-features --message-format=short -- -D warnings
  (( all )) && stage "TEST light" cargo test --no-default-features --message-format=short
fi

if (( js )); then
  # Playwright and its Chromium, once (PLAYWRIGHT names another copy)
  if [ -z "$PLAYWRIGHT" ] && [ ! -d tests/node_modules/playwright ]; then
    echo "Installing Playwright into tests/node_modules (once)"
    { npm ci --prefix tests --no-audit --no-fund && node tests/node_modules/playwright/cli.js install chromium; } >"$logs/check-npm.log" 2>&1 \
      || { echo "NODE FAILED: Playwright isn't installed (log: $logs/check-npm.log)"; exit 1; }
  fi
  node tests/run.js "${names[@]}" || fail=1
fi

if (( all )); then
  stage "DOCS" node tools/check-docs.js
  if cargo deny --version >/dev/null 2>&1; then
    stage "CRATES" cargo deny --color never check
  else
    fail=1
    echo "CRATES FAILED: cargo-deny is missing (cargo install cargo-deny --locked)"
  fi
  node tools/llama-advisories.js
fi
exit $fail
