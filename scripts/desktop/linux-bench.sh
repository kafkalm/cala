#!/bin/bash
# Run only in a private Openbox + Xvfb virtual machine. See docs/desktop-gpui.
set -euo pipefail
cd "$(dirname "$0")/../.."
test -n "$DISPLAY" && test "$DISPLAY" = "$CALA_X11_TEST_DISPLAY" || exit 2
export PROFILE=release
export CALA_X11_TEST_BIN=${CALA_X11_TEST_BIN:-"$PWD/.cala/delivery/Cala-GPUI-Linux-arm64/bin/cala-desktop"}
out=${CALA_TEST_OUTPUT:-"$PWD/.cala/qa/linux"}
mkdir -p "$out"
out=$(cd "$out" && pwd)
node scripts/desktop/baseline.cjs > "$out/baseline.json"
export CALA_X11_PROBE="$out/x11-probe"
cc -O2 -Wall -Wextra scripts/desktop/x11-probe.c -o "$CALA_X11_PROBE" -lX11 -lXtst -lXrandr
{
  date -u
  grep '^PRETTY_NAME=' /etc/os-release
  uname -m
  nproc
  node -p "require('./desktop/node_modules/electron/package.json').version"
  rustc -V
  xdpyinfo | grep 'dimensions:'
  if [ "${CALA_X11_REFRESH:-}" = 60 ]; then
    "$CALA_X11_PROBE" --xvfb-60hz
  else
    "$CALA_X11_PROBE" --rate
  fi
} > "$out/host.txt"
sha256sum "$CALA_X11_TEST_BIN" target/release/cala-core desktop/dist/index.html desktop/node_modules/electron/dist/electron > "$out/binaries.sha256"
menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
stream=(click=65,354 wait=640 click=1150,302 wait=1430 active click=1367,773 type=stream-72 key=Return wait=12000 active stream-end prompt=stream-72)
pixels=(active click=65,354 wait=770 click=1150,302 wait=3400 active input-session move=1191,527 wait=720 probe=idle active probe=scroll wait=760 probe=rise wait=520 input-up probe=fall wait=760 input-bottom click=1212,774 wait=480 type=a wait=610 active probe=type input-typed active key=Return wait=2700 prompt=awwwwwwwwwwwwwwwwww input-sent)
for scenario in ${CASES:-stream pixel motion}; do
  unset CALA_TEST_STREAM CALA_TEST_LONG
  case "$scenario" in
    stream) export CALA_TEST_STREAM=1; steps=("${stream[@]}") ;;
    motion) steps=(active click=65,354 move=5,3 wait=800 motion=first active wait=500 motion=repeat active) ;;
    pixel) export CALA_TEST_LONG=120; steps=("${pixels[@]}") ;;
    *) echo "Unknown test $scenario"; exit 2 ;;
  esac
  for ((n=1; n<=${TRIALS:-3}; n++)); do
    if ((n%2==1));then clients="GPUI Electron";else clients="Electron GPUI";fi
    for client in $clients; do
      dst="$out/$scenario/$client-$n"
      mkdir -p "$dst"
      echo "$(date -u +%T) $scenario $client $n"
      if [ "$client" = Electron ];then menu=$menu_height;else menu=0;fi
      CALA_TEST_OUTPUT="$dst" CLIENT="$client" CALA_X11_MENU_HEIGHT="$menu" \
        dbus-run-session -- node scripts/desktop/linux-test.cjs "${steps[@]}" > "$dst/run.log" 2>&1 || {
          tail -10 "$dst/run.log"
          exit 1
        }
      grep '^PASS' "$dst/run.log"
      echo PASS >> "$dst/run.log"
      cp "$out/binaries.sha256" "$dst"
    done
  done
done
sha256sum -c "$out/binaries.sha256"
if [ -f "$out/baseline.json" ]; then
  node scripts/desktop/baseline.cjs | cmp - "$out/baseline.json"
fi
