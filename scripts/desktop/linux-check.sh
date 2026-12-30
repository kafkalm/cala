#!/bin/bash
# Exercise a normal release executable on a private, throwaway X display.
set -euo pipefail
# Optional packaged-build checks. The regular CASES=accounts still compares
# GPUI and Electron. The incremental accounts case tests native form editing.
if [[ ${1:-} == --incremental ]]; then
  if (( $# < 3 )); then
    echo "Usage: bash $0 --incremental BUNDLE_DIR all|CASE [CASE ...]" >&2
    exit 2
  fi
  bundle=$(cd "$2" && pwd)
  shift 2
  incremental=(accounts provider connector terminal-page terminal-alt terminal-split quick-editor quick-quit
               terminal-modifiers terminal-clipboard topic-host terminal-extend)
  if [[ $# == 1 && $1 == all ]]; then set -- "${incremental[@]}"; fi
  selected=()
  for key in "$@"; do
    if [[ ! $key =~ ^[a-z-]+$ || " ${incremental[*]} " != *" $key "* ]]; then
      echo "Unknown incremental case: $key" >&2
      exit 2
    fi
    if [[ $key == accounts ]]; then key=account-form; fi
    selected+=("$key")
  done
  export CASES="${selected[*]}"
  export CALA_X11_TEST_BIN="$bundle/bin/cala-desktop"
  cd "$(dirname "$0")/../.."
  cmp "$bundle/bin/cala-core" target/release/cala-core
  test -x "$CALA_X11_TEST_BIN"
  mkdir -p .cala/qa
  : "${CALA_TEST_OUTPUT:=$(mktemp -d "$PWD/.cala/qa/x11.XXXXXXXX")}"
  mkdir -p "$CALA_TEST_OUTPUT"
  CALA_TEST_OUTPUT=$(cd "$CALA_TEST_OUTPUT" && pwd)
  XDG_RUNTIME_DIR=$(mktemp -d "$CALA_TEST_OUTPUT/runtime.XXXXXXXX")
  export CALA_TEST_OUTPUT XDG_RUNTIME_DIR NO_AT_BRIDGE=1 SHELL=/bin/zsh
  export CALA_EXTENSION_SOURCE_DIR="$PWD/connectors/dist"
  export LIBGL_ALWAYS_SOFTWARE=1 GPUI_ALLOW_SOFTWARE_RENDERING=1
  unset WAYLAND_DISPLAY CALA_TEST_WESTON_DISPLAY CALA_TEST_PURE_WAYLAND CALA_X11_MENU_HEIGHT GPUI_X11_SCALE_FACTOR TEST_GLOBAL
  unset CALA_TEST_PATCH CALA_TEST_READER
  echo "Output $CALA_TEST_OUTPUT"
  exec xvfb-run -a -s '-screen 0 1664x1040x24 -dpi 100 +extension GLX -noreset' bash -eu -c '
    export CALA_X11_TEST_DISPLAY="$DISPLAY"
    openbox --sm-disable > "$CALA_TEST_OUTPUT/wm.log" 2>&1 &
    wm=$!
    trap "kill $wm 2>/dev/null || true; wait $wm || true" EXIT
    sleep 1
    kill -0 "$wm"
    bash scripts/desktop/linux-check.sh
  '
fi
cd "$(dirname "$0")/../.."
test -n "$DISPLAY" && test "$DISPLAY" = "$CALA_X11_TEST_DISPLAY" || exit 2
export PROFILE=release
export CALA_X11_TEST_BIN=${CALA_X11_TEST_BIN:-"$PWD/target/release/cala-desktop"}
out=${CALA_TEST_OUTPUT:-"$PWD/.cala/qa/linux-check"}
mkdir -p "$out"
out=$(cd "$out" && pwd)
unset CLIENT CALA_TEST_EXTENSION STORY CALA_TEST_ACCOUNTS CALA_TEST_SYNTAX CALA_TEST_LONG CALA_TEST_STREAM CALA_TEST_RACE EMPTY SETUP THEME
bins=("$CALA_X11_TEST_BIN" target/release/cala-core)
if [[ " ${CASES:-} " =~ [[:space:]](layout|race|syntax|accounts|setup|grid|extensions)[[:space:]] || -d "$out/layout-Electron" ]]; then
  node scripts/desktop/baseline.cjs > "$out/baseline.json"
  bins+=(desktop/dist/index.html desktop/node_modules/electron/dist/electron)
fi
sha256sum "${bins[@]}" > "$out/binaries.sha256"
ime='set -eu
if [ "${CALA_TEST_PURE_WAYLAND:-}" = 1 ]; then
  env -u DISPLAY fcitx5 >"$CALA_TEST_OUTPUT/fcitx.log" 2>&1 &
else
  fcitx5 >"$CALA_TEST_OUTPUT/fcitx.log" 2>&1 &
fi
f=$!
trap "fcitx5-remote -e || true; wait $f || true" EXIT
sleep 1
fcitx5-remote -n
node scripts/desktop/linux-test.cjs "$@"'
scenario(){
  local key=$1
  shift
  local dir="$out/$key"
  mkdir -p "$dir"
  echo "$(date -u +%T) $key"
  local driver=(node scripts/desktop/linux-test.cjs)
  if [ "$key" = portal ]; then
    driver=(python3 scripts/desktop/portal-test.py "${driver[@]}")
  fi
  if [ "$key" = ime ] || [ "$key" = composition ]; then
    driver=(bash -c "$ime" --)
  fi
  CALA_TEST_OUTPUT="$dir" dbus-run-session -- "${driver[@]}" "$@" >"$dir/run.log" 2>&1 || {
    tail -14 "$dir/run.log"
    exit 1
  }
  grep -E '^scene |^PASS ' "$dir/run.log" | tail -2
  sha256sum -c "$out/binaries.sha256" --quiet
  cp "$out/binaries.sha256" "$dir"
  echo PASS >> "$dir/run.log"
}
if [ -n "${CALA_TEST_WESTON_DISPLAY:-}" ]; then
  scenario xwayland xws-board click=65,390 wait=710 xws-checkout click=1150,302 wait=1670 xws-session click=1403,87 wait=700 xws-expanded key=ctrl+b wait=700 xws-browser type=url key=Return wait=3700 xws-page served click=815,332 type=Hello wait=580 typed=Hello xws-web-input key=ctrl+l wait=600 xws-address key=ctrl+w wait=700 xws-web-closed
  exit
fi
session=(board click=65,354 wait=630 checkout click=1150,302 wait=1400 session click=1403,87 wait=700 expanded)
agents=(click=209,835 wait=990 click=339,403 wait=2440 move=5,3)
copy_first=(drag=734,211,780,211 wait=260 key=ctrl+Insert wait=330 copied=history click=793,330 wait=250)
terminal_entry=(click=65,354 wait=780 click=1150,302 wait=1670 click=1403,87 wait=950 key=ctrl+t wait=2070)
editor_entry=(click=65,354 wait=780 click=1150,283 wait=1670 click=1403,87 wait=950
              click=1362,88 wait=860 click=1286,211 wait=980 click=785,211 wait=740)
for key in ${CASES:-ime composition web memory terminal hotkey pdf chart wide scale theme drop focus picker find reader patch approval caret selection}; do
  case "$key" in
    account-form)
      CALA_TEST_ACCOUNTS=1 scenario accounts active "${agents[@]}" click=610,412 move=5,3 wait=920 account-list accounts=3 \
        click=1280,410 move=5,3 wait=770 account-add key=Escape wait=700 accounts=3 \
        click=1295,529 move=5,3 wait=780 account-edit key=ctrl+a type=Reef22 wait=470 account-changed key=Return wait=1200 alias-saved account-saved active ;;
    provider)
      scenario provider active "${agents[@]}" api-area click=1319,537 move=5,3 wait=880 api-form \
        click=732,430 move=5,3 wait=620 api-list click=718,636 move=5,3 wait=650 api-custom \
        click=732,327 key=ctrl+a type=Loopback move=5,3 wait=350 api-name provider-none \
        click=752,482 provider-base wait=490 click=752,539 type=local-only move=5,3 wait=480 api-ready \
        key=Return wait=1320 provider-saved api-saved active ;;
    connector)
      scenario connector active click=207,837 wait=850 click=331,328 wait=1930 move=5,3 connector-installed \
        click=1233,276 wait=850 move=5,3 connector-fields type=temporary wait=290 key=Return wait=530 connector-partial key=Escape wait=560 connector-closed connector-present active ;;
    terminal-page)
      scenario terminal-page active "${terminal_entry[@]}" grid=single history move=5,3 wait=920 term-tail "${copy_first[@]}" \
        key=shift+Prior move=5,3 wait=710 term-page-up "${copy_first[@]}" key=shift+Next move=5,3 wait=750 term-page-down "${copy_first[@]}" verify-page active ;;
    terminal-alt)
      scenario terminal-alt active "${terminal_entry[@]}" alt-init wait=370 term-alt-screen wheel=835,332,1 wait=320 wheel=835,332,-1 wait=750 alt-check move=5,3 wait=460 term-alt-done active ;;
    terminal-split)
      scenario terminal-split active "${terminal_entry[@]}" grid=single move=5,3 hold=split wait=1810 term-split grid=half hold=close wait=1040 term-after-close grid=single \
        key=ctrl+alt+d wait=1480 term-split-again grid=half key=ctrl+w wait=896 term-after-reopen grid=single active ;;
    quick-editor)
      CALA_TEST_PATCH=1 scenario quick-editor active "${editor_entry[@]}" click=852,256 move=5,3 wait=510 editor-before-quit fast-editor relaunch \
        active "${editor_entry[@]}" click=839,256 move=5,3 wait=510 editor-after-quit editor-check active ;;
    quick-quit)
      scenario quick-quit active click=65,354 wait=750 click=1150,283 wait=1590 move=5,3 key=Escape draft-empty fast-close active draft-closed \
        click=1150,283 wait=1590 move=5,3 click=1100,770 draft-after-close draft-check=close fast-quit relaunch \
        active click=65,354 wait=750 click=1150,283 wait=1590 move=5,3 click=1100,770 draft-after-quit draft-check=quit active ;;
    terminal-modifiers)
      scenario terminal-modifiers active "${terminal_entry[@]}" grid=single move=5,3 release-early=split wait=1850 term-split-early grid=half \
        release-early=close wait=1250 term-after-early-close grid=single active ;;
    terminal-clipboard)
      scenario terminal-clipboard active "${terminal_entry[@]}" grid=single history move=5,3 wait=910 \
        key=shift+Prior wait=700 drag=734,211,780,211 move=5,3 wait=380 term-select-above \
        key=shift+Next wait=680 term-below-selection key=ctrl+shift+c wait=280 copied-row=171 \
        drag=734,228,780,228 move=5,3 wait=380 term-select-below \
        key=shift+Prior wait=680 term-above-selection key=ctrl+shift+c wait=280 copied-row=207 active ;;
    topic-host)
      scenario topic-host active wait=900 click=65,354 wait=970 click=1365,86 wait=900 move=5,3 type=ReefTopic24 wait=760 topic-local destination=local \
        click=565,311 move=5,3 wait=540 topic-devices key=Up wait=270 key=Return wait=1070 topic-remote destination=remote \
        click=565,311 move=5,3 wait=540 key=Down wait=270 key=Return wait=1070 topic-return destination=return \
        click=613,396 key=ctrl+shift+Return move=5,3 wait=975 topic-unsent destination=modifier \
        key=ctrl+Return wait=1920 topic-submitted topic-created active ;;
    terminal-extend)
      scenario terminal-extend active "${terminal_entry[@]}" grid=single history move=5,3 wait=900 \
        key=shift+Prior wait=680 click=734,211 wait=360 term-anchor-171 \
        key=shift+Next wait=640 shift-click=734,211 move=5,3 term-extend-down key=ctrl+shift+c wait=260 copied-extended=171 \
        click=734,228 wait=340 key=shift+Prior wait=680 shift-click=734,228 move=5,3 term-extend-up key=ctrl+shift+c wait=260 copied-extended=172 \
        key=shift+Next wait=550 wide wait=960 click=734,211 wait=310 shift-click=741,211 move=5,3 term-wide-first key=ctrl+shift+c wait=260 copied-extended=first \
        click=741,211 wait=320 shift-click=756,211 move=5,3 term-wide-second key=ctrl+shift+c wait=260 copied-extended=second active ;;
    extensions)
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for client in GPUI Electron; do
        menu=0
        if [[ $client == Electron ]]; then menu=$menu_height; fi
        CLIENT=$client CALA_TEST_EXTENSION=1 CALA_X11_MENU_HEIGHT=$menu scenario "extensions-$client" active \
          click=210,839 wait=550 click=347,529 wait=1090 click=655,372 wait=1210 click=1120,438 move=5,3 wait=910 extension-edit \
          click=1234,386 wait=680 move=5,3 extension-add click=710,393 wait=450 click=692,450 wait=1170 dialog=zip \
          move=5,3 wait=1850 extension-zip extension=preview key=Escape wait=610 click=1234,386 wait=680 \
          click=834,393 wait=450 click=708,448 wait=1170 dialog=folder move=5,3 wait=1850 extension-inspect extension=preview \
          click=865,636 move=5,3 wait=1630 extension-installed extension=installed active
      done
      ;;
    selection)
      STORY=整理返回值 scenario selection active click=65,354 wait=630 click=1150,302 wait=2020 selection-start \
        drag=992,269,1113,676 wait=280 selection-span key=ctrl+c wait=220 copied=blocks \
        click=1298,308 wait=180 drag=992,349,1375,431 wait=280 selection-table key=ctrl+c wait=220 copied=table \
        click=1298,308 wait=180 drag=1006,540,1348,543 wait=280 selection-code key=ctrl+c wait=220 copied=body active
      ;;
    setup)
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for client in GPUI Electron; do
        menu=0
        if [[ $client == Electron ]]; then menu=$menu_height; fi
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu SETUP=1 EMPTY=1 scenario "setup-$client" active \
          move=5,3 wait=1620 setup-light move=1390,164 wait=680 move=1254,201 wait=380 install-cli \
          drag=1092,198,1378,224 wait=360 install-copy key=ctrl+c wait=230 copied=install \
          move=704,240 wait=495 click=547,164 wait=150 click=547,222 wait=260 move=1279,829 wait=590 install-batch \
          move=360,302 wait=412 click=547,164 wait=140 click=547,222 wait=170 \
          click=626,340 move=5,3 wait=1150 setup-components click=626,340 wait=480 \
          click=1367,833 wait=400 click=1367,833 wait=540 move=665,107 wait=700 install-purpose active
      done
      ;;
    accounts)
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for attempt in accounts accounts-2 accounts-3; do
        for client in GPUI Electron; do
          menu=0
          if [[ $client == Electron ]]; then menu=$menu_height; fi
          CLIENT=$client CALA_X11_MENU_HEIGHT=$menu CALA_TEST_ACCOUNTS=1 scenario "$attempt-$client" active \
            click=209,835 wait=740 click=339,403 wait=2250 click=610,412 move=5,3 wait=790 account-list \
            click=1280,410 move=5,3 wait=770 account-add key=Escape wait=680 \
            click=1328,531 move=5,3 wait=700 account-remove key=Escape wait=460 key=Return wait=460 key=Return wait=480 accounts=3 \
            key=Return wait=490 key=Tab wait=300 key=Return wait=1120 accounts=2 account-removed key=Return wait=960 account-reenter key=Escape wait=600 active
        done
      done
      ;;
    race)
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for client in GPUI Electron; do
        menu=0
        if [[ $client == Electron ]]; then menu=$menu_height; fi
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu EMPTY=1 CALA_TEST_RACE=1 scenario "race-$client" active \
          move=450,316 wait=710 race-many click=410,269 move=5,3 wait=930 race-roster \
          wheel=399,526,-1 move=5,3 wait=740 race-tick1 wheel=399,526,1 move=5,3 wait=740 race-return \
          wheel=399,526,-32 move=5,3 wait=740 race-tick32 wheel=399,526,-7 move=5,3 wait=680 race-last \
          wheel=399,526,-5 move=5,3 wait=640 race-check click=410,269 wait=760 \
          click=586,449 move=5,3 wait=1510 race-twenty click=340,234 wait=310 type=fixture-worker move=5,3 wait=740 race-filter \
          key=ctrl+a key=BackSpace wait=460 click=1383,95 move=5,3 wait=910 race-tabs-end \
          click=1268,134 move=5,3 wait=580 race-sheet key=Escape wait=560 key=shift+Tab key=Right key=Return wait=820 race-tabs-start \
          key=End key=space wait=710 click=1268,134 move=5,3 wait=440 type=fixture-worker wait=650 race-sheet-query \
          wheel=678,347,22 wait=510 click=667,325 move=5,3 wait=870 race-tabs-second active
      done
      ;;
    syntax)
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for client in GPUI Electron; do
        menu=0
        if [[ $client == Electron ]]; then menu=$menu_height; fi
        CLIENT=$client CALA_TEST_SYNTAX=1 CALA_X11_MENU_HEIGHT=$menu scenario "syntax-$client" active \
          click=65,354 wait=710 click=1150,302 wait=1500 click=1403,87 wait=710 click=1362,88 wait=900 \
          click=1286,211 move=5,3 wait=1510 syntax-read click=784,212 move=5,3 wait=700 syntax-edit \
          key=ctrl+Home key=Down key=End key=Left key=shift+Left key=5 wait=910 saved=change syntax-change \
          key=ctrl+z wait=940 saved=original key=ctrl+a click=751,212 move=5,3 wait=810 syntax-return active
      done
      ;;
    grid)
      first_line=(drag=734,211,780,211 wait=240 key=ctrl+Insert wait=280 copied=history click=793,330 wait=190)
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for client in GPUI Electron; do
        menu=0
        if [[ $client == Electron ]]; then menu=$menu_height; fi
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu scenario "grid-$client" active \
          click=65,354 wait=720 click=1150,302 wait=1500 click=1403,87 wait=860 key=ctrl+t wait=1980 \
          grid=single click=1127,175 wait=1470 grid=half key=ctrl+alt+d wait=1640 grid=third \
          key=ctrl+w wait=510 key=ctrl+w wait=510 history move=5,3 wait=1100 term-tail \
          move=1160,804 wait=380 drag=1160,804,1160,221 move=5,3 wait=1290 term-top \
          move=1160,225 wait=380 drag=1160,225,1160,821 move=5,3 wait=1290 term-return active \
          "${first_line[@]}" wheel=835,332,1 move=5,3 wait=980 term-wheel-one "${first_line[@]}" \
          wheel=835,332,17 move=5,3 wait=980 term-wheel-many "${first_line[@]}" \
          wheel=835,332,-18 move=5,3 wait=980 term-wheel-back "${first_line[@]}" \
          receipt move=5,3 wait=1050 term-long key=ctrl+alt+d wait=1590 term-wrapped \
          drag=734,211,930,230 wait=500 term-selected key=ctrl+Insert wait=360 copied=reflow \
          click=1030,321 wait=350 click=1153,175 move=5,3 wait=920 term-restored-width \
          drag=734,211,1146,211 wait=280 key=ctrl+Insert wait=370 copied=reflow active
      done
      ;;
    layout)
      # Compare actual client viewports at 1x on the same X display.
      # Use separate launches so a popup in one workflow cannot mask the next.
      menu_height=$(CALA_TEST_OUTPUT="$out" dbus-run-session -- node scripts/desktop/linux-test.cjs geometry)
      for client in GPUI Electron; do
        menu=0
        if [[ $client == Electron ]]; then menu=$menu_height; fi
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu scenario "layout-$client" active \
          move=5,3 wait=670 board-light drag=321,233,456,233 move=5,3 wait=365 heading-mark key=ctrl+c wait=390 copied=title \
          click=420,232 move=5,3 wait=520 heading-fold long-title=on wait=1820 heading-long \
          drag=321,233,381,233 move=5,3 wait=350 heading-partial key=ctrl+c wait=400 copied=partial long-title=off wait=1830 \
          click=483,232 wait=580 click=34,32 move=5,3 wait=840 board-dark click=34,32 wait=900 \
          click=1366,87 move=5,3 wait=670 topic click=852,304 move=5,3 wait=580 topic-project \
          click=811,438 move=5,3 wait=780 topic-selected click=602,392 move=5,3 wait=230 paste-draft topic-draft-end \
          key=ctrl+Home wait=720 topic-draft-start key=ctrl+End wait=720 draft-return \
          key=ctrl+shift+Home key=ctrl+c wait=620 copied=draft key=BackSpace wait=790 \
          click=943,513 move=5,3 wait=700 topic-race \
          key=Escape wait=590 click=1297,30 move=5,3 wait=740 notifications key=Escape wait=480 \
          click=1354,29 move=5,3 wait=1250 bot active
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu scenario "settings-$client" active \
          click=209,835 move=5,3 wait=940 settings click=342,239 move=5,3 wait=670 settings-2 \
          click=341,329 move=5,3 wait=1220 connectors click=339,403 move=5,3 wait=2500 agents active
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu scenario "resize-$client" active \
          click=65,354 wait=760 click=1150,302 wait=1540 click=1403,87 wait=730 click=1362,88 wait=910 click=1286,211 move=5,3 wait=1100 layout-default \
          click=716,374 wait=240 key=Right wait=310 key=End move=5,3 wait=690 layout-chat-end \
          key=Home wait=370 double=534,370 wait=490 click=1174,296 wait=270 key=Left wait=360 key=Home move=5,3 wait=560 layout-tree-home \
          double=1223,366 wait=440 click=1320,593 wait=320 key=Up wait=340 key=End move=5,3 wait=650 layout-changes-end \
          key=Home wait=650 layout-changes-home double=1352,260 move=5,3 wait=710 layout-reset active
        CLIENT=$client CALA_X11_MENU_HEIGHT=$menu scenario "chat-$client" active \
          key=ctrl+k move=5,3 wait=590 search key=Escape wait=570 \
          click=65,354 move=5,3 wait=750 project click=1152,302 move=5,3 wait=1400 session \
          click=1403,87 move=5,3 wait=850 expanded click=622,818 move=5,3 wait=1120 chat-agent \
          key=Escape wait=500 click=1362,88 move=5,3 wait=1100 workspace key=ctrl+t move=5,3 wait=2010 term-workspace active \
          click=1127,175 move=5,3 wait=1270 term-half drag=945,376,1035,376 move=5,3 wait=660 term-ratio-drag \
          double=952,376 move=5,3 wait=640 click=1010,311 key=ctrl+alt+d wait=1590 move=5,3 term-deep active \
          drag=961,851,768,851 wait=610 move=5,3 term-start drag=824,851,1119,851 move=5,3 wait=610 term-end active
      done
      ;;
    caret) scenario caret click=65,354 wait=720 click=1150,302 wait=1830 move=1200,450 key=Escape type=GPUI caret=idle key=Left caret=resume key=Right wait=150 caret-ready key=Return wait=2100 caret-sent prompt=GPUI ;;
    composition) XMODIFIERS=@im=fcitx GTK_IM_MODULE=fcitx QT_IM_MODULE=fcitx LANG=C.UTF-8 scenario composition click=65,354 wait=720 click=1150,302 wait=1700 click=1403,87 wait=900 click=750,770 key=Escape wait=440 compose=${CALA_IME_ROUNDS:-100} ime-receipt ;;
    ime) XMODIFIERS=@im=fcitx GTK_IM_MODULE=fcitx QT_IM_MODULE=fcitx LANG=C.UTF-8 scenario ime click=65,354 wait=720 click=1150,302 wait=1700 click=1403,87 wait=900 click=750,770 key=ctrl+space wait=580 type=zhongwen wait=640 rel-pinyin key=space wait=550 rel-chinese type=shuru wait=540 rel-pinyin2 key=space wait=440 rel-chinese2 type=ceshi key=Escape wait=400 rel-cancelled key=ctrl+space type=GPUI wait=440 rel-chinese3 key=Return wait=2260 rel-sent-ime prompt=中文输入GPUI ;;
    memory) scenario memory "${session[@]}" key=ctrl+b wait=870 type=url key=Return wait=3880 served page processes \
      click=133,836 wait=1170 monitor click=327,783 wait=470 click=289,744 move=5,3 wait=920 monitor-web \
      click=33,733 move=5,3 wait=780 monitor-process key=Escape wait=660 key=ctrl+w wait=1630 \
      click=133,836 move=5,3 wait=1100 monitor-closed ;;
    webclip)
      # Select the actual suggestion, copy to WebKit, cut back into the GPUI
      # composer, append more text and return it to the page. Check every hop.
      text=Hello帮我检查这次提交的改动Cala
      scenario webclip "${session[@]}" click=593,765 type=Cala key=ctrl+a key=ctrl+c wait=240 source \
        key=ctrl+b wait=700 browser type=url key=Return wait=3700 page served click=805,298 type=Hello wait=580 typed=Hello web-input \
        key=ctrl+v wait=450 from-cala typed="$text" key=ctrl+a key=ctrl+x wait=320 web-cut typed= \
        click=481,763 key=ctrl+a key=ctrl+v wait=450 from-web type=Next key=ctrl+a key=ctrl+c wait=320 \
        click=805,298 key=ctrl+a key=ctrl+v wait=570 web-loop typed="${text}Next" key=ctrl+l wait=600 address key=ctrl+w wait=700 web-closed
      ;;
    web) scenario web "${session[@]}" key=ctrl+b wait=700 browser type=url key=Return wait=3700 page served click=805,298 type=Hello wait=580 typed=Hello web-input key=ctrl+l wait=600 address key=ctrl+w wait=700 web-closed ;;
    terminal) scenario terminal "${session[@]}" key=ctrl+t wait=1850 type=gi wait=740 term-gi key=ctrl+u wait=380 term-clear shell type=printf%20%2701234i_W%5Cn%27 key=Return wait=510 term-result chdir wait=800 terminal-cwd double=1063,175 wait=320 terminal-folder key=ctrl+c wait=250 copied=path click=834,248 wait=330 key=ctrl+alt+d wait=1400 term-double key=ctrl+w key=ctrl+w wait=830 term-closed ;;
    portal) TEST_GLOBAL=1 scenario portal board portal=foreign wait=520 portal-other \
        portal=off wait=200 portal=activate wait=560 portal-revoked \
        portal=on wait=240 portal=activate wait=1310 bot-hotkey portal=activate wait=750 bot-after ;;
    hotkey) TEST_GLOBAL=1 scenario hotkey board minimize wait=510 key=ctrl+shift+k wait=1500 bot-hotkey active key=ctrl+shift+k wait=750 bot-after ;;
    pdf) STORY=整理附件 scenario pdf click=65,354 wait=580 click=1150,302 wait=1700 artifacts click=1403,87 wait=800 pdf-links click=574,486 wait=2200 pdf click=1114,254 wait=330 click=805,254 wait=460 click=869,254 wait=720 pdf-page2 click=878,390 key=ctrl+w wait=620 closed-pdf ;;
    resources)
        scenario resources wait=2100 click=130,838 move=5,3 wait=1250 resources \
          click=365,430 move=5,3 wait=780 resource-memory \
          click=325,782 move=5,3 wait=500 resource-menu click=286,745 move=5,3 wait=880 resource-types ;;
    chart)
        # Leave the pointer over the embedded document for Escape. A hovered
        # native X11 child must not swallow keys meant for the search input.
        STORY=展开退款分布 scenario chart click=65,354 wait=650 click=1150,302 wait=3200 recovery-chart \
          click=1032,522 wait=1200 chart-open click=33,30 wait=1800 chart-dark \
          wheel=1117,551,3 wait=540 chart-move key=ctrl+k wait=570 chart-search key=Escape wait=430 chart-back \
          key=ctrl+k wait=460 click=920,406 wait=570 chart-dismiss \
          key=ctrl+k wait=460 click=1020,406 wait=870 chart-live ;;
    wide) STORY=生成宽图表 scenario wide board click=65,354 wait=630 checkout click=1150,302 wait=2700 viz-file click=1403,87 wait=1000 viz-wide click=376,457 wait=620 viz-wide-open ;;
    scale) GPUI_X11_SCALE_FACTOR=1.25 scenario scale click=83,448 wait=780 click=1220,379 wait=1670 scale-session click=1397,110 wait=770 key=ctrl+b wait=900 type=url key=Return wait=2900 scale-page served key=ctrl+w wait=530 scale-back ;;
    theme) scenario theme board click=35,30 wait=790 move=8,91 dark click=35,30 wait=50 click=35,30 wait=630 move=8,98 reversed click=35,30 wait=730 move=4,103 light ;;
    approval) scenario approval click=72,313 wait=770 click=456,241 wait=1410 click=1065,441 wait=720 details \
      drag=1021,485,1245,545 wait=310 selection key=ctrl+c wait=250 copied=cwd \
      drag=1021,464,1050,665 wait=310 all key=ctrl+c wait=250 copied=json ;;
    reader) CALA_TEST_READER=1 scenario reader "${session[@]}" click=1362,88 wait=850 click=1286,211 wait=980 source \
      drag=773,256,799,256 wait=320 key=ctrl+c wait=220 copied=word \
      key=shift+Right key=shift+Right key=shift+Right key=shift+Right key=shift+Right wait=220 key=ctrl+c wait=190 copied=keys \
      drag=773,256,1125,299 wait=280 selection key=ctrl+c wait=260 copied=wrap \
      key=ctrl+a wait=280 key=ctrl+c wait=240 copied=source key=End wait=600 bottom key=Home wait=580 top ;;
    patch) CALA_TEST_PATCH=1 scenario patch "${session[@]}" click=1362,88 wait=850 click=1286,211 wait=920 click=818,211 wait=850 changes \
      drag=835,296,1030,296 wait=280 patch-selected key=ctrl+c wait=200 copied=line \
      drag=835,274,1030,296 wait=280 multi key=ctrl+c wait=200 copied=lines \
      drag=835,502,910,866,1500 wait=260 key=ctrl+c wait=200 copied=edge edge key=Home wait=360 \
      key=ctrl+a wait=200 key=ctrl+c wait=220 copied=all key=End wait=420 bottom key=Home wait=420 top ;;
    find) STORY=检索退款 scenario find click=65,354 wait=730 click=1150,302 wait=2200 session click=1011,455 wait=1400 file click=781,210 wait=640 source key=ctrl+f wait=450 type=1 wait=680 matches match=matches,top key=Return wait=620 next match=next,bottom key=shift+Return wait=560 back match=back,top key=Escape wait=440 cleared match=cleared,none ;;
    picker) scenario picker click=227,256 move=5,3 wait=780 project-new click=886,468 wait=860 dialog=cancel active \
         click=886,468 wait=760 dialog=project active project-picked key=Escape wait=740 click=227,256 wait=660 \
         click=886,468 wait=760 dialog=child active project-child key=Escape wait=550 click=1365,86 wait=560 \
         click=498,447 move=5,3 wait=780 dialog=attachment active topic-picked ;;
    focus) scenario focus key=Tab wait=260 key=ctrl+n wait=510 click=850,306 move=5,3 wait=450 projects key=shift+Tab wait=260 last key=Tab wait=270 first key=shift+Tab wait=310 key=Return wait=650 key=Tab wait=200 type=feedback wait=510 focus-selected selected=Checkout key=Escape wait=510 cancelled ;;
    drop) scenario drop click=1365,86 wait=540 new-topic drop=0,3 move=5,3 wait=780 staged draft=3 drop=3,8 move=5,3 wait=840 eight draft=8 relaunch click=1365,86 wait=580 restored draft=8 move=591,325 wait=220 hover click=591,325 wait=400 first-removed key=space wait=450 next-removed remaining=6 key=Escape wait=540 cancelled click=1365,86 wait=620 cleared cancelled ;;
    *) echo "Unknown scenario $key"; exit 2 ;;
  esac
done
if [ -f "$out/baseline.json" ]; then
  node scripts/desktop/baseline.cjs | cmp - "$out/baseline.json"
fi
