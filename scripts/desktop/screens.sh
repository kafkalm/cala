#!/bin/sh
# Release binaries + the production Electron bundle must already be built.
set -eu
cd "$(dirname "$0")/../.."
export PROFILE=release CALA_TEST_OUTPUT="${CALA_TEST_OUTPUT:-$PWD/.cala/qa/acceptance}"
bench="${BENCH_DIR:-$PWD/.cala/qa/benchmarks}/chat"
node scripts/desktop/references.cjs
node scripts/desktop/check.cjs --compare
if [ -f "$bench/run.log" ] && grep -qx PASS "$bench/run.log"; then
  cp "$bench"/performance.json "$bench"/electron-long.png "$bench"/native-long.png "$CALA_TEST_OUTPUT/"
fi
python3 -B scripts/desktop/ui-report.py --input "$CALA_TEST_OUTPUT"
python3 -B scripts/desktop/ui-report.py --verify
