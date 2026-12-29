#!/bin/bash
# Measured macOS runs. Keep the dedicated workspaces and GUI clients serial.
set -euo pipefail
cd "$(dirname "$0")/../.."
export PROFILE=release TRIALS=${TRIALS:-3} TURNS=120
out=${BENCH_DIR:-"$PWD/.cala/qa/benchmarks"}
mkdir -p "$out"
out=$(cd "$out" && pwd)
unset SETUP EMPTY THEME CLIENT CAPTURE_BINARY CALA_TEST_UNIQUE_LOGS BREAKDOWN
artifacts=(target/release/{examples/capture,cala-desktop,cala-core})
# Keep traces from interrupted/failed attempts but do not ingest partial results.
node scripts/desktop/baseline.cjs > "$out/baseline.json"
shasum -a 256 "${artifacts[@]}" > "$out/binaries.sha256"
{
  date -u
  sw_vers
  sysctl machdep.cpu.brand_string hw.memsize hw.ncpu
  echo "AppleShowScrollBars=${CALA_TEST_SCROLLBARS:-system}"
  rustc -V
  node -v
  node -p "require('./desktop/node_modules/electron/package.json').version"
} > "$out/host.txt"
failed=0
# Only keep a positive lock indication. A missing key is not evidence that a
# physical display was active. Do not record other console session metadata.
function log_screen_state {
  if /usr/sbin/ioreg -n Root -d 1 -l | grep -F '"CGSSessionScreenIsLocked"=Yes' >/dev/null; then
    echo "screen locked $1"
  fi
}
function measure_desktop {
  local name=$1 script=$2
  shift 2
  if [ -n "${CASES:-}" ]; then
    case " $CASES " in *" $name "*) ;; *) return 0 ;; esac
  fi
  local dst="$out/$name"
  mkdir -p "$dst"
  echo "$(date -u +%T) start $name"
  uptime > "$dst/run.log"
  log_screen_state start >> "$dst/run.log"
  if env CALA_TEST_OUTPUT="$dst" "$@" node "scripts/desktop/$script.cjs" >> "$dst/run.log" 2>&1; then
    echo "$(date -u +%T) PASS $name"
    cp "$out/binaries.sha256" "$out/baseline.json" "$dst/"
    log_screen_state end >> "$dst/run.log"
    echo PASS >> "$dst/run.log"
  elif [ "$name" = pace ] && grep -Eq '^ASSERT FAILED [a-z]+ frame callback timeout visible=false ' "$dst/run.log"; then
    echo "$(date -u +%T) SKIP pace, window invisible"
    cp "$out/binaries.sha256" "$out/baseline.json" "$dst/"
    log_screen_state end >> "$dst/run.log"
    echo 'SKIP window invisible' >> "$dst/run.log"
  else
    echo "$(date -u +%T) FAIL $name"
    failed=1
  fi
}
measure_desktop chat performance
measure_desktop board board-memory
measure_desktop paging paging-test CALA_TEST_UNIQUE_LOGS=1
measure_desktop scrollbar scrollbar-test CALA_TEST_SCROLLBARS=Always
measure_desktop capacity capacity TRIALS="${CAPACITY_TRIALS:-5}" REOPENS=20 CLOSE_MS=60000 EVENT_COUNTS="${EVENT_COUNTS:-0,100,10000}"
measure_desktop preferences preferences-memory
measure_desktop pace interaction IDLE_MS=18000
measure_desktop work work IDLE_MS=18000
measure_desktop reopen photo-memory CALA_DESKTOP_BENCH=1 TRIALS=1 REPEAT=5
measure_desktop photos photo-memory CALA_DESKTOP_BENCH=1
measure_desktop tabs browser-memory
measure_desktop tray tray-memory
measure_desktop terminal terminal-memory
measure_desktop source source-memory DOCUMENT_KIND=rust
measure_desktop markdown source-memory DOCUMENT_KIND=markdown
measure_desktop stream stream
if [ -n "${BASE_CAPTURE:-}" ]; then
  shasum -a 256 "$BASE_CAPTURE" > "$out/old-driver.sha256"
  measure_desktop baseline stream CLIENT=GPUI CAPTURE_BINARY="$BASE_CAPTURE"
fi
measure_desktop logs retention-test TURNS=160
measure_desktop electron-logs retention-test TURNS=160 CLIENT=electron
measure_desktop unique retention-test TURNS=160 CALA_TEST_UNIQUE_LOGS=1
measure_desktop electron-unique retention-test TURNS=160 CLIENT=electron CALA_TEST_UNIQUE_LOGS=1
measure_desktop history history-memory DIFFERENT=30 PASSES=3 CLOSE_MS=300000
node scripts/desktop/baseline.cjs | cmp - "$out/baseline.json"
shasum -a 256 -c "$out/binaries.sha256"
exit "$failed"
