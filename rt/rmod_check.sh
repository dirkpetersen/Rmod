#!/bin/bash
# Run the regression tests against the Rust port (rmod) and summarize.
# Usage: rt/rmod_check.sh [rt/<test> ...]   (no args: all tests)
# Needs tm (Hermes) in PATH.
set -u
top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top" || exit 1

(cd rmod && cargo build --release -q) || { echo "rmod build failed"; exit 1; }

envf=$(mktemp)
trap 'rm -f "$envf"' EXIT
# tm drops most env vars but keeps BASH_ENV, so RMOD_BIN goes through a file.
echo "export RMOD_BIN=$top/rmod/target/release/rmod" > "$envf"

[ $# -eq 0 ] && set -- rt
BASH_ENV=$envf tm "$@" > /dev/null 2>&1

pass=0; fail=0; failed=()
for tdesc in $(find "$@" -name '*.tdesc' -not -path '*/t1/*' | sort); do
  t=$(dirname "$tdesc")
  # only a run dir made by this call counts (newer than $envf)
  run=$(find "$t"/t1 -mindepth 1 -maxdepth 1 -type d -newer "$envf" 2>/dev/null | sort | tail -1)
  if [ -n "$run" ] && grep -q 'testresult = "passed"' "$run"/t1.result 2>/dev/null; then
    pass=$((pass + 1))
  else
    fail=$((fail + 1)); failed+=("$t|$run")
  fi
done

for f in "${failed[@]}"; do
  t=${f%%|*}; run=${f#*|}
  echo "=== FAILED: $t"
  [ -z "$run" ] && { echo "  (no run directory)"; continue; }
  for x in out.txt err.txt; do
    echo "--- diff $t/$x $run/$x"
    diff "$t/$x" "$run/$x" 2>&1 | head -15
  done
done
echo "rmod_check: $pass passed, $fail failed"
[ $fail -eq 0 ]
