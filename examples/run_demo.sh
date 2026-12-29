#!/usr/bin/env bash
# Regenerate the committed examples/ reports (report.txt, report.md, report.json)
# from the bundled JUnit XML samples. Inputs, flags and paths are fixed, so every
# output is byte-for-byte reproducible. Used by CI: after running,
# `git diff --exit-code -- examples/` must be clean.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT_DIR="${PYTEST_SLOW_REPORT_DEMO_OUT:-$ROOT/examples}"
mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
PY="${PYTHON:-python3}"

if [ -n "${PYTEST_SLOW_REPORT_BIN:-}" ]; then
  BIN="$PYTEST_SLOW_REPORT_BIN"
elif command -v pytest-slow-report >/dev/null 2>&1; then
  BIN="pytest-slow-report"
else
  BIN="$PY -m pytest_slow_report"
  export PYTHONPATH="$ROOT/src${PYTHONPATH:+:$PYTHONPATH}"
fi

run() { $BIN "$@"; }

expect_exit() {
  local expected="$1"
  shift
  local status=0
  run "$@" >/dev/null 2>&1 || status=$?
  if [ "$status" -ne "$expected" ]; then
    echo "::error::expected exit $expected from '$*' but got $status" >&2
    exit 1
  fi
}

# Work inside a scratch directory whose relative layout is exactly "examples/<sample>",
# so reports always show the same relative paths no matter where the repo is checked out.
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/examples"
cp "$ROOT/examples/baseline.xml" "$ROOT/examples/current.xml" "$ROOT/examples/run2.xml" "$WORK/examples/"
cd "$WORK"

# 1) the main report: two current runs (current.xml + run2.xml) compared against baseline.xml
run analyze examples/current.xml examples/run2.xml --baseline examples/baseline.xml --top 5 \
  --format text --output examples/report.txt
run analyze examples/current.xml examples/run2.xml --baseline examples/baseline.xml --top 5 \
  --format markdown --output examples/report.md
run analyze examples/current.xml examples/run2.xml --baseline examples/baseline.xml --top 5 \
  --format json --output examples/report.json

# 2) exit codes: regression gate, clean comparison, errors
expect_exit 1 analyze examples/current.xml --baseline examples/baseline.xml --fail-on-regression
expect_exit 0 analyze examples/baseline.xml --baseline examples/baseline.xml --fail-on-regression
expect_exit 0 analyze examples/current.xml
expect_exit 0 analyze examples/current.xml --fail-on-regression
expect_exit 0 analyze examples/current.xml --baseline examples/baseline.xml --regress-ms 2000
expect_exit 0 version
printf 'not xml at all\n' > broken.xml
expect_exit 2 analyze missing.xml
expect_exit 2 analyze broken.xml
expect_exit 2 analyze examples/current.xml --format yaml
expect_exit 2 analyze examples/current.xml --top -1
expect_exit 2 analyze examples/current.xml --regress-ms -5

# 3) single report without a baseline still renders an (empty) baseline-free report
run analyze examples/current.xml --top 3 --format markdown > single.md
grep -q 'Slowest tests (top 3)' single.md
if grep -q 'Baseline comparison' single.md; then
  echo "::error::baseline section appeared without --baseline" >&2
  exit 1
fi

# 4) no ANSI escape codes in any committed report
for name in report.txt report.md report.json; do
  if grep -q $'\x1b\[' "examples/$name"; then
    echo "::error::ANSI escape found in examples/$name" >&2
    exit 1
  fi
done

for name in report.txt report.md report.json; do
  cp "examples/$name" "$OUT_DIR/$name"
done

echo "examples regenerated: report.txt report.md report.json"
